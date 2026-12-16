//! The git, `gh` and `circleci` runs each host's daemon told of: the newest
//! one by one, and each sample's added up by command.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use multishell_core::model::project::HostName;
use multishell_daemon::ProgramRun;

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunTally {
    pub(crate) run_count: usize,
    pub(crate) total_duration: Duration,
    pub(crate) slowest_duration: Duration,
    /// `None` where no run's was read.
    pub(crate) peak_memory: Option<u64>,
}

pub(super) fn tallies_by_command<'a>(
    runs: impl Iterator<Item = &'a ProgramRun>,
) -> HashMap<String, RunTally> {
    let mut tallies: HashMap<String, RunTally> = HashMap::new();
    for run in runs {
        let tally = tallies.entry(run.command.clone()).or_default();
        tally.run_count += 1;
        tally.total_duration += run.duration;
        tally.slowest_duration = tally.slowest_duration.max(run.duration);
        tally.peak_memory = tally
            .peak_memory
            .max(run.exit_usage.and_then(|usage| usage.peak_footprint));
    }
    tallies
}

#[cfg(test)]
pub(super) mod tests {
    use multishell_daemon::resource_usage::ExitUsage;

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

    #[test]
    fn a_commands_runs_add_up_to_their_count_time_slowest_and_highest_peak() {
        let runs = [
            run("git status", 10, Some(5)),
            run("git status", 40, None),
            run("gh pr list", 900, None),
            run("git status", 20, Some(9)),
        ];

        let tallies = tallies_by_command(runs.iter());

        assert_eq!(
            tallies["git status"],
            RunTally {
                run_count: 3,
                total_duration: Duration::from_millis(70),
                slowest_duration: Duration::from_millis(40),
                peak_memory: Some(9),
            }
        );
        assert_eq!(tallies["gh pr list"].peak_memory, None);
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
