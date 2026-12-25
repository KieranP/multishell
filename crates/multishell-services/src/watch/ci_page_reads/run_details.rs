//! When one run's workflows and report are read, and the read itself.

use std::path::Path;
use std::time::SystemTime;

use super::super::ServicePace;
use crate::ci_run::{CiRun, CiRunDetails};
use crate::readings::LastRead;
use crate::tool_runner::InstalledTool;
use crate::{circleci, has_not_passed};

#[derive(Default)]
pub(super) struct RunRead {
    /// The run as it stood when last asked about; `None` where it is due
    /// however recent that was, and what a read under way answers is of no use.
    pub(super) asked: Option<(CiRun, SystemTime)>,
    pub(super) is_reading: bool,
}

impl RunRead {
    pub(super) fn is_due(
        &self,
        run: &CiRun,
        details: Option<&CiRunDetails>,
        pace: &ServicePace,
        now: SystemTime,
    ) -> bool {
        if self.is_reading {
            return false;
        }
        let Some((asked_about, asked_at)) = &self.asked else {
            return true;
        };
        // Read before this end, its jobs may have gone on since.
        let has_read_this_end = asked_about.is_finished && asked_about.status == run.status;
        if run.is_finished && !has_read_this_end {
            return true;
        }
        let interval = match run.is_under_way() {
            true => pace.under_way,
            false => pace.poll,
        };
        !is_read_to_the_end(run, details) && !has_not_passed(interval, *asked_at, now)
    }

    pub(super) fn is_before_rerun(&self, run: &CiRun) -> bool {
        let asked_about = self.asked.as_ref().map(|(run, _)| run);
        asked_about.is_some_and(|it| it.is_finished) && !run.is_finished
    }
}

/// A finished run's jobs no longer change, nor what it reports.
fn is_read_to_the_end(run: &CiRun, details: Option<&CiRunDetails>) -> bool {
    let Some(details) = details else {
        return false;
    };
    let has_report = details.report.has_current_answer() || !run.has_failure_report();
    run.is_finished && details.workflows.has_current_answer() && has_report
}

pub(super) fn unread_details(run: &str) -> CiRunDetails {
    CiRunDetails {
        run: run.to_owned(),
        workflows: LastRead::default(),
        report: LastRead::default(),
    }
}

pub(super) async fn read_details(
    circleci: &InstalledTool,
    runs_in: &Path,
    mut details: CiRunDetails,
    reads_report: bool,
) -> CiRunDetails {
    let run = details.run.clone();
    let reading_report = async {
        match reads_report {
            true => Some(circleci::failure_report_of(circleci, runs_in, &run).await),
            false => None,
        }
    };
    let (workflows, report) = tokio::join!(
        circleci::workflows_of(circleci, runs_in, &run),
        reading_report,
    );
    details.workflows.take(workflows);
    match report {
        Some(report) => details.report.take(report),
        None => details.report = LastRead::default(),
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci_run::CiRunStatus::{self, Failed, Passed, Running};

    const PACE: ServicePace = ServicePace::STANDARD;

    fn run(status: CiRunStatus, is_finished: bool) -> CiRun {
        CiRun {
            id: "r1".to_owned(),
            branch: "feat".to_owned(),
            commit: "abc1234".to_owned(),
            subject: None,
            status,
            is_finished,
            created_at: None,
            repository: None,
        }
    }

    fn is_due(asked_about: CiRun, run: &CiRun, waited: std::time::Duration) -> bool {
        let asked_at = SystemTime::now();
        let read = RunRead {
            asked: Some((asked_about, asked_at)),
            is_reading: false,
        };
        read.is_due(run, None, &PACE, asked_at + waited)
    }

    #[test]
    fn a_page_whose_copy_of_a_run_lags_the_one_read_waits_out_the_pace_all_the_same() {
        let (ended, lagging) = (run(Passed, true), run(Running, false));

        assert!(!is_due(ended.clone(), &lagging, PACE.under_way / 2));
        assert!(is_due(ended, &lagging, PACE.under_way));
    }

    #[test]
    fn a_run_read_while_it_went_is_read_once_more_as_it_ends() {
        let (going, ended) = (run(Failed, false), run(Failed, true));

        assert!(!is_due(going.clone(), &going, PACE.under_way / 2));
        assert!(is_due(going, &ended, PACE.under_way / 2));
        assert!(!is_due(ended.clone(), &ended, PACE.under_way / 2));
    }
}
