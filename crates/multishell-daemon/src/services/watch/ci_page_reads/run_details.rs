//! When one run's workflows and report are read, and the read itself.

use std::path::Path;
use std::time::SystemTime;

use super::super::ServicePace;
use crate::services::ci_run::{CiRun, CiRunDetails};
use crate::services::readings::ServiceReadFailure;
use crate::services::tool_runner::InstalledTool;
use crate::services::{circleci, has_not_passed};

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
    let has_workflows = details.workflows.is_some() && details.failure.is_none();
    let has_report = details.report.is_some() && details.report_failure.is_none();
    run.is_finished && has_workflows && (has_report || !run.has_failure_report())
}

pub(super) fn unread_details(run: &str) -> CiRunDetails {
    CiRunDetails {
        run: run.to_owned(),
        workflows: None,
        failure: None,
        report: None,
        report_failure: None,
    }
}

pub(super) async fn read_details(
    circleci: &InstalledTool,
    project: &Path,
    mut details: CiRunDetails,
    reads_report: bool,
) -> CiRunDetails {
    let run = details.run.clone();
    let reading_report = async {
        match reads_report {
            true => Some(circleci::failure_report_of(circleci, project, &run).await),
            false => None,
        }
    };
    let (workflows, report) = tokio::join!(
        circleci::workflows_of(circleci, project, &run),
        reading_report,
    );
    keep_last_read(&mut details.workflows, &mut details.failure, workflows);
    match report {
        Some(report) => keep_last_read(&mut details.report, &mut details.report_failure, report),
        None => (details.report, details.report_failure) = (None, None),
    }
    details
}

/// A failed read leaves what was read before it.
fn keep_last_read<Read>(
    last_read: &mut Option<Read>,
    failure: &mut Option<ServiceReadFailure>,
    read: Result<Read, ServiceReadFailure>,
) {
    match read {
        Ok(read) => (*last_read, *failure) = (Some(read), None),
        Err(why) => *failure = Some(why),
    }
}
