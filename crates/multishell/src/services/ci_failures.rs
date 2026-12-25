//! What the newest run lists that Send can carry: its failed jobs, then the text
//! of its report that names none. See docs/design/services/send-feedback.md.

use std::hash::{DefaultHasher, Hash, Hasher};

use gpui::App;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_services::{CiFailureReport, CiJob, CiRun, CiRunStatus, CiWorkflow};

use super::ci_page::{CiPage, ci_page};
use super::page_readings::{details_of, failure_report_of};
use crate::files_panel::PanelPage;
use crate::handoff::choices::{ItemKey, ItemSource, SendableItem};
use crate::handoff::send_claim::send_phase;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::worktree_choices::{change_choices, items_offer};
use crate::workspace_state::saved_workspace;

/// Where the page lists a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CiFailurePlace {
    Job {
        workflow_index: usize,
        job_index: usize,
    },
    RunOutput,
}

pub(crate) struct CiFailure {
    pub(crate) place: CiFailurePlace,
    pub(crate) item: SendableItem,
}

/// The run the page's card shows, with what was read of it.
pub(super) struct NewestRun<'a> {
    pub(super) run: &'a CiRun,
    pub(super) workflows: &'a [CiWorkflow],
    pub(super) report: Option<&'a CiFailureReport>,
}

impl<'a> NewestRun<'a> {
    /// `None` before its workflows are read: the whole report would be one Run
    /// output, sent again as jobs once they land.
    fn of(run: &'a CiRun, worktree: &Worktree, cx: &'a App) -> Option<NewestRun<'a>> {
        Some(NewestRun {
            run,
            workflows: details_of(run, worktree, cx)?.workflows.answer.as_deref()?,
            report: failure_report_of(run, worktree, cx),
        })
    }

    pub(super) fn shown_in(worktree: &Worktree, cx: &'a App) -> Option<NewestRun<'a>> {
        match ci_page(worktree, cx) {
            CiPage::Run(run) => NewestRun::of(run, worktree, cx),
            _ => None,
        }
    }

    /// In the page's order, each checked at first.
    pub(super) fn failures(&self) -> Vec<CiFailure> {
        if self.run.status == CiRunStatus::Passed {
            return Vec::new();
        }
        let workflows = self.workflows.iter().enumerate();
        let jobs = workflows.flat_map(|(workflow_index, workflow)| {
            let jobs = workflow.jobs.iter().enumerate();
            let failed = jobs.filter(|(_, job)| self.has_failed(workflow, job));
            failed.map(move |(job_index, job)| self.job_failure(workflow_index, job_index, job))
        });
        jobs.chain(self.run_output_failure()).collect()
    }

    /// One the report speaks of can have a status that says neither. One that
    /// passed shares a failed one's names, as a rerun's does.
    fn has_failed(&self, workflow: &CiWorkflow, job: &CiJob) -> bool {
        let is_reported = || {
            let report = self.report;
            report.is_some_and(|it| it.excerpt_of(&workflow.name, &job.name).is_some())
        };
        match job.status {
            CiRunStatus::Failed => true,
            CiRunStatus::Passed => false,
            _ => is_reported(),
        }
    }

    fn job_failure(&self, workflow_index: usize, job_index: usize, job: &CiJob) -> CiFailure {
        CiFailure {
            place: CiFailurePlace::Job {
                workflow_index,
                job_index,
            },
            item: checked_at_first(ItemKey::CiJob {
                run: self.run.id.clone(),
                workflow_index,
                job_index,
                job: job.id.clone(),
                has_report: self.report.is_some(),
            }),
        }
    }

    fn run_output_failure(&self) -> Option<CiFailure> {
        let unplaced = self.report?.unplaced_among(self.workflows);
        if unplaced.is_empty() {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        for excerpt in unplaced {
            excerpt.text.hash(&mut hasher);
        }
        Some(CiFailure {
            place: CiFailurePlace::RunOutput,
            item: checked_at_first(ItemKey::CiRunOutput {
                run: self.run.id.clone(),
                text_hash: hasher.finish(),
            }),
        })
    }
}

fn checked_at_first(key: ItemKey) -> SendableItem {
    SendableItem {
        key,
        starts_checked: true,
    }
}

fn items_of(failures: Vec<CiFailure>) -> Vec<SendableItem> {
    failures.into_iter().map(|it| it.item).collect()
}

/// For the rows of the newest run. An earlier one is history, and sends nothing.
pub(crate) fn ci_failures(run: &CiRun, worktree: &Worktree, cx: &App) -> Vec<CiFailure> {
    NewestRun::of(run, worktree, cx)
        .map(|it| it.failures())
        .unwrap_or_default()
}

/// The CI page's, for its foot.
pub(crate) fn ci_failures_offer(worktree: &WorktreeId, cx: &App) -> SendOffer {
    if let Some(phase) = send_phase(PanelPage::CiRuns, worktree, cx) {
        return SendOffer::Reading(phase.words());
    }
    let shown_in = saved_workspace(cx).and_then(|it| it.worktree(worktree));
    let newest = shown_in.and_then(|it| NewestRun::shown_in(it, cx));
    let failures = newest.map(|it| it.failures()).unwrap_or_default();
    items_offer(PanelPage::CiRuns, worktree, &items_of(failures), cx)
}

/// After a page read. A failed run whose report is not read keeps its choices,
/// as a job sent with its report would come back unsent.
pub(super) fn forget_unlisted_ci_choices(worktree: &WorktreeId, cx: &mut App) {
    let listed_in = saved_workspace(cx).and_then(|it| it.worktree(worktree));
    let Some(newest) = listed_in.and_then(|it| NewestRun::shown_in(it, cx)) else {
        return;
    };
    if newest.run.status == CiRunStatus::Failed && newest.report.is_none() {
        return;
    }
    let listed = items_of(newest.failures());
    change_choices(worktree, cx, |it| it.keep_only(&listed, ItemSource::CiRun));
}

#[cfg(test)]
mod tests {
    use multishell_services::CiFailureExcerpt;

    use super::super::samples::{ci_job, ci_run};
    use super::*;

    fn workflow(name: &str, jobs: Vec<CiJob>) -> CiWorkflow {
        CiWorkflow {
            name: name.to_owned(),
            status: CiRunStatus::Failed,
            jobs,
        }
    }

    fn report(excerpts: &[(Option<&str>, &str)]) -> CiFailureReport {
        let excerpt = |(job, text): &(Option<&str>, &str)| CiFailureExcerpt {
            workflow: None,
            job: job.map(str::to_owned),
            text: (*text).to_owned(),
            cut_lines: 0,
        };
        CiFailureReport {
            excerpts: excerpts.iter().map(excerpt).collect(),
            is_cut_short: false,
        }
    }

    fn failures(
        status: CiRunStatus,
        workflows: &[CiWorkflow],
        report: Option<&CiFailureReport>,
    ) -> Vec<CiFailure> {
        NewestRun {
            run: &ci_run("abc1234", status),
            workflows,
            report,
        }
        .failures()
    }

    fn places(failures: &[CiFailure]) -> Vec<CiFailurePlace> {
        failures.iter().map(|it| it.place).collect()
    }

    fn job_at(workflow_index: usize, job_index: usize) -> CiFailurePlace {
        CiFailurePlace::Job {
            workflow_index,
            job_index,
        }
    }

    #[test]
    fn failed_jobs_and_those_the_report_speaks_of_come_first_but_never_one_that_passed() {
        let workflows = [
            workflow(
                "build",
                vec![
                    ci_job("lint", CiRunStatus::Passed),
                    ci_job("test", CiRunStatus::Failed),
                ],
            ),
            workflow(
                "docs",
                vec![
                    ci_job("links", CiRunStatus::Unknown),
                    ci_job("spelling", CiRunStatus::Unknown),
                ],
            ),
        ];
        let report = report(&[
            (Some("lint"), "boom"),
            (Some("links"), "broken link"),
            (None, "bad config"),
        ]);

        let listed = failures(CiRunStatus::Failed, &workflows, Some(&report));

        assert_eq!(
            places(&listed),
            [job_at(0, 1), job_at(1, 0), CiFailurePlace::RunOutput]
        );
        assert!(listed.iter().all(|it| it.item.starts_checked));
    }

    #[test]
    fn a_cancelled_runs_failed_job_can_be_sent_and_a_passed_runs_cannot() {
        let workflows = [workflow(
            "build",
            vec![ci_job("flaky", CiRunStatus::Failed)],
        )];

        let cancelled = failures(CiRunStatus::Cancelled, &workflows, None);

        assert_eq!(places(&cancelled), [job_at(0, 0)]);
        assert!(failures(CiRunStatus::Passed, &workflows, None).is_empty());
    }

    #[test]
    fn two_jobs_of_one_name_with_no_ids_are_two_items() {
        let unidentified = CiJob {
            id: None,
            ..ci_job("test", CiRunStatus::Failed)
        };
        let twice = workflow("build", vec![unidentified.clone(), unidentified]);

        let listed = failures(CiRunStatus::Failed, &[twice], None);

        assert_ne!(listed[0].item.key, listed[1].item.key);
    }

    #[test]
    fn other_run_output_from_a_rerun_of_the_same_run_is_another_item() {
        let key = |text| {
            let report = report(&[(None, text)]);
            let mut listed = failures(CiRunStatus::Failed, &[], Some(&report));
            listed.remove(0).item.key
        };

        assert_eq!(key("bad config"), key("bad config"));
        assert_ne!(key("bad config"), key("still bad"));
    }
}
