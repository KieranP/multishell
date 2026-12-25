//! What this process ran and handled while an app's debug tools are on: every
//! git, `gh` and `circleci`, and every state report. See docs/design/debug-tools.md.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use multishell_subprocess::recordings::{Recordings, note_in_each};
use multishell_subprocess::run_recording::{ProgramRun, RecordedRuns, RunRecording};
use serde::{Deserialize, Serialize};

static STATE_REPORTS: Recordings<WorkTally> = Recordings::new();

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

/// Records until dropped.
pub(crate) struct Recording {
    runs: RunRecording,
    state_reports: Arc<Mutex<WorkTally>>,
}

impl Recording {
    pub(crate) fn start() -> Recording {
        Recording {
            runs: RunRecording::start(),
            state_reports: STATE_REPORTS.start(),
        }
    }

    pub(crate) fn take(&self) -> RecordedWork {
        let RecordedRuns {
            started,
            under_way,
            finished,
        } = self.runs.take();
        let mut state_reports = self
            .state_reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        RecordedWork {
            runs_started: started,
            runs_under_way: under_way,
            finished_runs: finished,
            state_reports: std::mem::take(&mut *state_reports),
        }
    }
}

/// `handling`, timed as a state report's while anything records.
pub(crate) async fn timing_state_report<R>(handling: impl Future<Output = R>) -> R {
    let recordings = STATE_REPORTS.under_way();
    if recordings.is_empty() {
        return handling.await;
    }
    let started = Instant::now();
    let handled = handling.await;
    let duration = started.elapsed();
    note_in_each(&recordings, |reports| reports.add(duration, 0));
    handled
}

#[cfg(test)]
mod tests {
    use super::*;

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
