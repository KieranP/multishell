//! What this process ran and handled while an app's debug tools are on: every
//! git, `gh` and `circleci`, and every state report. See Docs/design/debug-tools.md.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::program_command_name::recorded_command_name;
use crate::resource_usage::ExitUsage;

/// Past this the oldest go, as an app held up for long stops asking.
const MOST_FINISHED_RUNS: usize = 5_000;

/// One for the process, as a program is started far from any connection.
static RECORDER: Recorder = Recorder {
    recordings: Mutex::new(Vec::new()),
};

/// One program run to its end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramRun {
    /// The program, its subcommand and its flags, less any value.
    pub command: String,
    pub directory: String,
    pub duration: Duration,
    /// `None` where it was let go of before it ended.
    pub exit_usage: Option<ExitUsage>,
}

/// One kind of work added up: how often, how long and what it wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkTally {
    pub count: u64,
    pub total_duration: Duration,
    pub slowest_duration: Duration,
    pub bytes_written: u64,
}

impl WorkTally {
    pub fn add(&mut self, duration: Duration, bytes_written: u64) {
        self.merge(&WorkTally {
            count: 1,
            total_duration: duration,
            slowest_duration: duration,
            bytes_written,
        });
    }

    pub fn merge(&mut self, other: &WorkTally) {
        self.count += other.count;
        self.total_duration += other.total_duration;
        self.slowest_duration = self.slowest_duration.max(other.slowest_duration);
        self.bytes_written += other.bytes_written;
    }

    /// `None` where nothing was done.
    pub fn mean_duration(&self) -> Option<Duration> {
        u32::try_from(self.count)
            .ok()
            .and_then(|count| self.total_duration.checked_div(count))
    }
}

/// What was done since the last one taken.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedWork {
    pub runs_started: u64,
    /// Still going now, of those started since the recording was.
    pub runs_under_way: u64,
    pub finished_runs: Vec<ProgramRun>,
    pub state_reports: WorkTally,
}

#[derive(Default)]
struct Recorder {
    recordings: Mutex<Vec<Weak<Mutex<RecordedWork>>>>,
}

/// Records until dropped.
pub(crate) struct Recording(Arc<Mutex<RecordedWork>>);

impl Recording {
    pub(crate) fn start() -> Recording {
        RECORDER.record()
    }

    pub(crate) fn take(&self) -> RecordedWork {
        let mut work = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let runs_under_way = work.runs_under_way;
        std::mem::replace(
            &mut *work,
            RecordedWork {
                runs_under_way,
                ..RecordedWork::default()
            },
        )
    }
}

/// `None` while nothing records, and for a program that is not one of them.
pub(crate) fn begin_run(
    program: &Path,
    arguments: &[impl AsRef<OsStr>],
    directory: &Path,
) -> Option<RunUnderWay> {
    RECORDER.begin_run(program, arguments, directory)
}

/// `handling`, timed as a state report's while anything records.
pub(crate) async fn timing_state_report<R>(handling: impl Future<Output = R>) -> R {
    let recordings = RECORDER.recordings_now();
    if recordings.is_empty() {
        return handling.await;
    }
    let started = Instant::now();
    let handled = handling.await;
    let duration = started.elapsed();
    in_each(&recordings, |work| work.state_reports.add(duration, 0));
    handled
}

impl Recorder {
    fn record(&self) -> Recording {
        let work = Arc::new(Mutex::new(RecordedWork::default()));
        let mut recordings = self
            .recordings
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        recordings.retain(|recording| recording.strong_count() > 0);
        recordings.push(Arc::downgrade(&work));
        Recording(work)
    }

    fn recordings_now(&self) -> Vec<Weak<Mutex<RecordedWork>>> {
        let recordings = self
            .recordings
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        recordings
            .iter()
            .filter(|recording| recording.strong_count() > 0)
            .cloned()
            .collect()
    }

    fn begin_run(
        &self,
        program: &Path,
        arguments: &[impl AsRef<OsStr>],
        directory: &Path,
    ) -> Option<RunUnderWay> {
        let recordings = self.recordings_now();
        if recordings.is_empty() {
            return None;
        }
        let command = recorded_command_name(program, arguments)?;
        in_each(&recordings, |work| {
            work.runs_started += 1;
            work.runs_under_way += 1;
        });
        Some(RunUnderWay {
            recordings,
            command,
            directory: directory.to_string_lossy().into_owned(),
            started: Instant::now(),
            exit_usage: None,
        })
    }
}

fn in_each(recordings: &[Weak<Mutex<RecordedWork>>], note: impl Fn(&mut RecordedWork)) {
    for work in recordings.iter().filter_map(Weak::upgrade) {
        note(&mut work.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// Dropping it ends the run, so one let go of unawaited is not under way forever.
pub(crate) struct RunUnderWay {
    recordings: Vec<Weak<Mutex<RecordedWork>>>,
    command: String,
    directory: String,
    started: Instant,
    pub(crate) exit_usage: Option<ExitUsage>,
}

impl Drop for RunUnderWay {
    fn drop(&mut self) {
        let run = ProgramRun {
            command: std::mem::take(&mut self.command),
            directory: std::mem::take(&mut self.directory),
            duration: self.started.elapsed(),
            exit_usage: self.exit_usage,
        };
        in_each(&self.recordings, |work| {
            work.runs_under_way = work.runs_under_way.saturating_sub(1);
            if work.finished_runs.len() == MOST_FINISHED_RUNS {
                work.finished_runs.remove(0);
            }
            work.finished_runs.push(run.clone());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_run(recorder: &Recorder) -> Option<RunUnderWay> {
        recorder.begin_run(
            Path::new("/usr/bin/git"),
            &["status", "--porcelain"],
            Path::new("/repo"),
        )
    }

    #[test]
    fn nothing_is_timed_until_a_recording_starts_or_once_it_is_dropped() {
        let recorder = Recorder::default();
        assert!(status_run(&recorder).is_none());

        let recording = recorder.record();
        assert!(status_run(&recorder).is_some());

        drop(recording);
        assert!(status_run(&recorder).is_none());
    }

    #[test]
    fn a_take_hands_over_the_runs_since_the_last_and_keeps_those_under_way() {
        let recorder = Recorder::default();
        let recording = recorder.record();
        let hung = status_run(&recorder);
        drop(status_run(&recorder));

        let work = recording.take();
        assert_eq!((work.runs_started, work.runs_under_way), (2, 1));
        assert_eq!(work.finished_runs.len(), 1);
        assert_eq!(work.finished_runs[0].command, "git status --porcelain");
        assert_eq!(work.finished_runs[0].directory, "/repo");

        let quiet = recording.take();
        assert_eq!((quiet.runs_started, quiet.runs_under_way), (0, 1));
        assert!(quiet.finished_runs.is_empty());
        drop(hung);
        assert_eq!(recording.take().runs_under_way, 0);
    }

    #[test]
    fn a_run_begun_for_one_recording_ends_in_no_later_one() {
        let recorder = Recorder::default();
        let first = recorder.record();
        let run = status_run(&recorder);
        drop(first);
        let second = recorder.record();
        drop(run);
        assert_eq!(second.take(), RecordedWork::default());
    }

    #[test]
    fn each_connections_recording_is_given_every_run() {
        let recorder = Recorder::default();
        let recordings = [recorder.record(), recorder.record()];
        drop(status_run(&recorder));
        for recording in recordings {
            assert_eq!(recording.take().finished_runs.len(), 1);
        }
    }

    #[test]
    fn tallies_add_up_and_keep_the_slowest() {
        let mut tally = WorkTally::default();
        tally.add(Duration::from_millis(5), 10);
        tally.add(Duration::from_millis(2), 1);
        assert_eq!(tally.count, 2);
        assert_eq!(tally.total_duration, Duration::from_millis(7));
        assert_eq!(tally.slowest_duration, Duration::from_millis(5));
        assert_eq!(tally.bytes_written, 11);
    }
}
