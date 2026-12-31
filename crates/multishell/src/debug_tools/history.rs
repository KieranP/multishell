//! One second's figures, and the last quarter of an hour of them.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, SystemTime};

use multishell_daemon::WorkTally;
use multishell_platform::resource_usage::MemoryPressure;

use super::activity_meter::ActivityCounts;
use super::frame_watch::FrameRate;
use super::run_log::RunTally;
use super::thread_cpu::ThreadCpu;

/// Fifteen minutes, the longest a load average is taken over.
pub(crate) const SAMPLES_KEPT: usize = 900;

/// A second's worth, or longer where a stall held it. A figure the system
/// would not give is `None`, never zero.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DebugSample {
    /// Counts up across the tools going off and on, so one who follows the
    /// samples never sees a number again.
    pub(crate) sequence: usize,
    pub(crate) taken_at: SystemTime,
    /// Since the sample before.
    pub(crate) elapsed: Duration,
    pub(crate) frame_rate: FrameRate,
    pub(crate) app_cpu_percent: Option<f64>,
    /// Everything the app started on this machine, panes and git alike.
    pub(crate) children_cpu_percent: f64,
    pub(crate) thread_cpu: Option<ThreadCpu>,
    /// The app's whole footprint, its panes' terminals included.
    pub(crate) app_memory: Option<u64>,
    /// What the panes' terminals held, part of `app_memory`.
    pub(crate) terminal_memory: u64,
    pub(crate) children_memory: u64,
    /// Since launch.
    pub(crate) peak_memory: Option<u64>,
    pub(crate) activity: ActivityCounts,
    /// Files, pipes and sockets.
    pub(crate) open_file_count: Option<usize>,
    pub(crate) memory_pressure: Option<MemoryPressure>,
    /// Folders the file watcher reported changed.
    pub(crate) file_event_count: Option<u64>,
    /// git, `gh` and `circleci` runs, on every host.
    pub(crate) runs_started: u64,
    /// Still going, which a git hung on a dead mount stays.
    pub(crate) runs_under_way: u64,
    /// Those that ended, by command.
    pub(crate) runs: HashMap<String, RunTally>,
    /// Each report a shell or a hook sent, as its host's daemon handled it.
    pub(crate) state_reports: WorkTally,
    pub(crate) state_saves: WorkTally,
    /// What `multishell debug mark` named, oldest first.
    pub(crate) marks: Vec<String>,
}

/// Oldest first.
#[derive(Default)]
pub(super) struct DebugHistory {
    samples: VecDeque<DebugSample>,
    next_sequence: usize,
}

impl DebugHistory {
    pub(super) fn next_sequence(&self) -> usize {
        self.next_sequence
    }

    pub(super) fn append(&mut self, sample: DebugSample) {
        self.next_sequence = sample.sequence + 1;
        self.samples.push_back(sample);
        if self.samples.len() > SAMPLES_KEPT {
            self.samples.pop_front();
        }
    }

    /// The numbering goes on from here.
    pub(super) fn clear(&mut self) {
        self.samples = VecDeque::new();
    }

    pub(super) fn latest(&self) -> Option<&DebugSample> {
        self.samples.back()
    }

    pub(super) fn newest(&self, count: usize) -> impl Iterator<Item = &DebugSample> {
        let skipped = self.samples.len().saturating_sub(count);
        self.samples.iter().skip(skipped)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn sample(sequence: usize) -> DebugSample {
        DebugSample {
            sequence,
            taken_at: SystemTime::UNIX_EPOCH,
            elapsed: Duration::from_secs(1),
            frame_rate: FrameRate {
                frames_per_second: None,
                longest_frame: None,
            },
            app_cpu_percent: None,
            children_cpu_percent: 0.0,
            thread_cpu: None,
            app_memory: None,
            terminal_memory: 0,
            children_memory: 0,
            peak_memory: None,
            activity: ActivityCounts::default(),
            open_file_count: None,
            memory_pressure: None,
            file_event_count: None,
            runs_started: 0,
            runs_under_way: 0,
            runs: HashMap::new(),
            state_reports: WorkTally::default(),
            state_saves: WorkTally::default(),
            marks: Vec::new(),
        }
    }

    #[test]
    fn the_history_keeps_fifteen_minutes_and_gives_its_newest_oldest_first() {
        let mut history = DebugHistory::default();
        for _ in 0..901 {
            history.append(sample(history.next_sequence()));
        }

        let numbers =
            |count| -> Vec<usize> { history.newest(count).map(|it| it.sequence).collect() };
        assert_eq!(numbers(2), [899, 900]);
        assert_eq!(numbers(5_000).len(), 900);
        assert_eq!(numbers(5_000)[0], 1);
    }

    #[test]
    fn a_cleared_history_numbers_on_from_where_it_was() {
        let mut history = DebugHistory::default();
        history.append(sample(history.next_sequence()));
        history.clear();

        assert_eq!(history.latest(), None);
        assert_eq!(history.next_sequence(), 1);
    }
}
