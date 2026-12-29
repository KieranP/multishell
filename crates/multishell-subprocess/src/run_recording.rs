//! What this process ran while an app's debug tools are on: every run its caller named.
//! See docs/design/debug-tools.md.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::exit_usage::ExitUsage;
use crate::recordings::{Recordings, note_in_each};

/// Past this the oldest go, as an app held up for long stops asking.
const MOST_FINISHED_RUNS: usize = 5_000;

/// One for the process, as a program is started far from any connection.
static RECORDER: Recorder = Recorder {
    recordings: Recordings::new(),
};

/// One program run to its end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramRun {
    /// As `Launch::recorded_name`.
    pub command: String,
    pub directory: String,
    pub duration: Duration,
    /// `None` where it was let go of before it ended.
    pub exit_usage: Option<ExitUsage>,
}

/// What was run since the last one taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordedRuns {
    pub started: u64,
    /// Still going now, of those started since the recording was.
    pub under_way: u64,
    pub finished: Vec<ProgramRun>,
}

#[derive(Default)]
struct Recorder {
    recordings: Recordings<RecordedRuns>,
}

/// Records until dropped.
pub struct RunRecording(Arc<Mutex<RecordedRuns>>);

impl RunRecording {
    pub fn start() -> RunRecording {
        RECORDER.record()
    }

    pub fn take(&self) -> RecordedRuns {
        let mut runs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let under_way = runs.under_way;
        std::mem::replace(
            &mut *runs,
            RecordedRuns {
                under_way,
                ..RecordedRuns::default()
            },
        )
    }
}

/// `None` while nothing records, and for a run with no name.
pub(crate) fn begin_run(name: Option<&str>, directory: &Path) -> Option<RunUnderWay> {
    RECORDER.begin_run(name, directory)
}

impl Recorder {
    fn record(&self) -> RunRecording {
        RunRecording(self.recordings.start())
    }

    fn begin_run(&self, name: Option<&str>, directory: &Path) -> Option<RunUnderWay> {
        let recordings = self.recordings.under_way();
        if recordings.is_empty() {
            return None;
        }
        let command = name?.to_owned();
        note_in_each(&recordings, |runs| {
            runs.started += 1;
            runs.under_way += 1;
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

/// Dropping it ends the run, so one let go of unawaited is not under way forever.
pub(crate) struct RunUnderWay {
    recordings: Vec<Weak<Mutex<RecordedRuns>>>,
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
        note_in_each(&self.recordings, |runs| {
            runs.under_way = runs.under_way.saturating_sub(1);
            if runs.finished.len() == MOST_FINISHED_RUNS {
                runs.finished.remove(0);
            }
            runs.finished.push(run.clone());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_run(recorder: &Recorder) -> Option<RunUnderWay> {
        recorder.begin_run(Some("git status --porcelain"), Path::new("/repo"))
    }

    #[test]
    fn a_run_with_no_name_is_not_recorded() {
        let recorder = Recorder::default();
        let recording = recorder.record();
        assert!(recorder.begin_run(None, Path::new("/repo")).is_none());
        assert_eq!(recording.take(), RecordedRuns::default());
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

        let runs = recording.take();
        assert_eq!((runs.started, runs.under_way), (2, 1));
        assert_eq!(runs.finished.len(), 1);
        assert_eq!(runs.finished[0].command, "git status --porcelain");
        assert_eq!(runs.finished[0].directory, "/repo");

        let quiet = recording.take();
        assert_eq!((quiet.started, quiet.under_way), (0, 1));
        assert!(quiet.finished.is_empty());
        drop(hung);
        assert_eq!(recording.take().under_way, 0);
    }

    #[test]
    fn a_run_begun_for_one_recording_ends_in_no_later_one() {
        let recorder = Recorder::default();
        let first = recorder.record();
        let run = status_run(&recorder);
        drop(first);
        let second = recorder.record();
        drop(run);
        assert_eq!(second.take(), RecordedRuns::default());
    }

    #[test]
    fn each_connections_recording_is_given_every_run() {
        let recorder = Recorder::default();
        let recordings = [recorder.record(), recorder.record()];
        drop(status_run(&recorder));
        for recording in recordings {
            assert_eq!(recording.take().finished.len(), 1);
        }
    }
}
