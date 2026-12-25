//! The git, `gh` and `circleci` runs each host's daemon told of: the newest
//! one by one, and each sample's added up by command.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use multishell_core::model::project::HostName;
use multishell_subprocess::run_recording::ProgramRun;

/// Bounded as the history is, a burst of status reads being hundreds.
const RUNS_KEPT: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoggedRun {
    /// The sample it ended in.
    pub(crate) sample: usize,
    /// `None` for this machine.
    pub(crate) host: Option<HostName>,
    pub(crate) run: ProgramRun,
}

/// Oldest first.
#[derive(Default)]
pub(super) struct RunLog {
    runs: VecDeque<LoggedRun>,
}

impl RunLog {
    pub(super) fn append(&mut self, run: LoggedRun) {
        if self.runs.len() == RUNS_KEPT {
            self.runs.pop_front();
        }
        self.runs.push_back(run);
    }

    pub(super) fn newest(&self, count: usize) -> impl Iterator<Item = &LoggedRun> {
        self.runs.iter().skip(self.runs.len().saturating_sub(count))
    }
}

/// One command's runs added up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunTally {
    pub(crate) run_count: u32,
    pub(crate) total_duration: Duration,
    pub(crate) slowest_duration: Duration,
    pub(crate) slowest_place: Option<RunPlace>,
    /// `None` where no run's was read.
    pub(crate) peak_memory: Option<u64>,
    /// Over the runs whose peak was read, which the mean is of.
    measured_run_count: u64,
    added_peak_memory: u64,
}

/// Where a run was, its directory meaning nothing without the host.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RunPlace {
    /// `None` for this machine.
    pub(crate) host: Option<HostName>,
    pub(crate) directory: String,
}

impl RunTally {
    fn of(host: Option<&HostName>, run: &ProgramRun) -> RunTally {
        let peak_memory = run.exit_usage.and_then(|usage| usage.peak_footprint);
        RunTally {
            run_count: 1,
            total_duration: run.duration,
            slowest_duration: run.duration,
            slowest_place: Some(RunPlace {
                host: host.cloned(),
                directory: run.directory.clone(),
            }),
            peak_memory,
            measured_run_count: u64::from(peak_memory.is_some()),
            added_peak_memory: peak_memory.unwrap_or_default(),
        }
    }

    pub(crate) fn merge(&mut self, other: &RunTally) {
        self.run_count += other.run_count;
        self.total_duration += other.total_duration;
        if other.slowest_duration > self.slowest_duration || self.slowest_place.is_none() {
            self.slowest_duration = other.slowest_duration;
            self.slowest_place.clone_from(&other.slowest_place);
        }
        self.peak_memory = self.peak_memory.max(other.peak_memory);
        self.measured_run_count += other.measured_run_count;
        self.added_peak_memory += other.added_peak_memory;
    }

    pub(crate) fn mean_duration(&self) -> Duration {
        self.total_duration
            .checked_div(self.run_count)
            .unwrap_or_default()
    }

    pub(crate) fn mean_peak_memory(&self) -> Option<u64> {
        self.added_peak_memory.checked_div(self.measured_run_count)
    }
}

pub(super) fn tallies_by_command(
    runs: &[(Option<HostName>, ProgramRun)],
) -> HashMap<String, RunTally> {
    let mut tallies: HashMap<String, RunTally> = HashMap::new();
    for (host, run) in runs {
        tallies
            .entry(run.command.clone())
            .or_default()
            .merge(&RunTally::of(host.as_ref(), run));
    }
    tallies
}

#[cfg(test)]
pub(super) mod tests {
    use multishell_subprocess::exit_usage::ExitUsage;

    use super::*;

    pub(crate) fn run(command: &str, milliseconds: u64, peak_memory: Option<u64>) -> ProgramRun {
        ProgramRun {
            command: command.to_owned(),
            directory: "/repo".to_owned(),
            duration: Duration::from_millis(milliseconds),
            exit_usage: peak_memory.map(|peak| ExitUsage {
                pid: 7,
                cpu_time: Duration::from_millis(100),
                peak_footprint: Some(peak),
            }),
        }
    }

    /// One run of `command`, `directory` being on this machine.
    pub(crate) fn tally_of(
        milliseconds: u64,
        directory: &str,
        peak_memory: Option<u64>,
    ) -> RunTally {
        let run = ProgramRun {
            directory: directory.to_owned(),
            ..run("git", milliseconds, peak_memory)
        };
        RunTally::of(None, &run)
    }

    #[test]
    fn a_commands_runs_add_up_to_their_count_time_slowest_and_highest_peak() {
        let runs = [
            (None, run("git status", 10, Some(5))),
            (Some("build-box".to_owned()), run("git status", 40, None)),
            (None, run("gh pr list", 900, None)),
            (None, run("git status", 20, Some(9))),
        ];

        let tallies = tallies_by_command(&runs);

        let status = &tallies["git status"];
        assert_eq!(status.run_count, 3);
        assert_eq!(status.total_duration, Duration::from_millis(70));
        assert_eq!(status.slowest_duration, Duration::from_millis(40));
        let slowest_host = |tally: &RunTally| tally.slowest_place.clone().unwrap().host;
        assert_eq!(slowest_host(status).as_deref(), Some("build-box"));
        assert_eq!(status.peak_memory, Some(9));
        assert_eq!(status.mean_peak_memory(), Some(7));
        let list = &tallies["gh pr list"];
        assert_eq!((list.peak_memory, list.mean_peak_memory()), (None, None));
    }

    #[test]
    fn an_instant_run_still_says_where_it_was_and_a_tally_of_none_has_no_mean() {
        let tallies = tallies_by_command(&[(None, run("git status", 0, None))]);
        assert!(tallies["git status"].slowest_place.is_some());
        assert_eq!(RunTally::default().mean_duration(), Duration::ZERO);
    }

    #[test]
    fn the_log_keeps_the_newest_thousand_runs() {
        let mut log = RunLog::default();
        for sample in 0..1_001 {
            log.append(LoggedRun {
                sample,
                host: None,
                run: run("git status", 1, None),
            });
        }
        let samples = |count| -> Vec<usize> { log.newest(count).map(|it| it.sample).collect() };
        assert_eq!(samples(2), [999, 1_000]);
        assert_eq!(samples(5_000).len(), 1_000);
        assert_eq!(samples(5_000)[0], 1);
    }
}
