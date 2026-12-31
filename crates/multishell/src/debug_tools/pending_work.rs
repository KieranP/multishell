//! What was done since the last sample, until the next one takes it.

use std::collections::HashMap;

use multishell_core::model::project::HostName;
use multishell_daemon::{RecordedWork, WorkTally};
use multishell_subprocess::run_recording::ProgramRun;

#[derive(Default)]
pub(super) struct PendingWork {
    pub(super) marks: Vec<String>,
    pub(super) state_saves: WorkTally,
    pub(super) state_reports: WorkTally,
    pub(super) runs_started: u64,
    /// By the host they ran on, `None` for this machine.
    pub(super) finished_runs: Vec<(Option<HostName>, ProgramRun)>,
    /// As each host last told, which the next telling replaces.
    runs_under_way: HashMap<Option<HostName>, u64>,
}

impl PendingWork {
    pub(super) fn add(&mut self, host: Option<&HostName>, work: RecordedWork) {
        let RecordedWork {
            runs_started,
            runs_under_way,
            finished_runs,
            state_reports,
        } = work;
        self.runs_started += runs_started;
        self.runs_under_way.insert(host.cloned(), runs_under_way);
        self.finished_runs
            .extend(finished_runs.into_iter().map(|run| (host.cloned(), run)));
        self.state_reports.merge(&state_reports);
    }

    /// A host gone takes its runs with it.
    pub(super) fn keep_hosts(&mut self, is_connected: impl Fn(&HostName) -> bool) {
        self.runs_under_way
            .retain(|host, _| host.as_ref().is_none_or(&is_connected));
    }

    pub(super) fn runs_under_way(&self) -> u64 {
        self.runs_under_way.values().sum()
    }

    /// Starts afresh, but for the runs still under way.
    pub(super) fn take(&mut self) -> PendingWork {
        let runs_under_way = self.runs_under_way.clone();
        std::mem::replace(
            self,
            PendingWork {
                runs_under_way,
                ..PendingWork::default()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::run_log::tests::run;
    use super::*;

    fn told(started: u64, under_way: u64) -> RecordedWork {
        let mut work = RecordedWork {
            runs_started: started,
            runs_under_way: under_way,
            finished_runs: vec![run("git status", 1, None)],
            ..RecordedWork::default()
        };
        work.state_reports.add(Duration::from_millis(3), 0);
        work
    }

    #[test]
    fn what_each_host_tells_adds_up_until_taken_and_its_running_count_stays() {
        let host: HostName = "build-box".to_owned();
        let mut pending = PendingWork::default();
        pending.add(None, told(2, 1));
        pending.add(Some(&host), told(5, 4));
        pending.add(Some(&host), told(1, 3));

        let taken = pending.take();
        assert_eq!(taken.runs_started, 8);
        assert_eq!(taken.runs_under_way(), 4);
        assert_eq!(taken.state_reports.count, 3);
        let hosts: Vec<_> = taken.finished_runs.iter().map(|(host, _)| host).collect();
        assert_eq!(hosts, [&None, &Some(host.clone()), &Some(host)]);

        assert_eq!(pending.runs_started, 0);
        assert!(pending.finished_runs.is_empty());
        assert_eq!(pending.runs_under_way(), 4);
        pending.keep_hosts(|_| false);
        assert_eq!(pending.runs_under_way(), 1);
    }
}
