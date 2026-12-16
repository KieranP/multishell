//! What the panel's pull request and CI pages last heard of each worktree: its
//! checks and review threads, its branch's last runs and what each one read did. See
//! Docs/design/services/marks-and-pages.md.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, Global};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{
    CiFailureReport, CiPageReading, CiRun, CiRunDetails, CiRunHistory, CiWorkflow, PullRequest,
    PullRequestChecks, PullRequestPageReading, ReviewThreads,
};

use super::ci_failures::forget_unlisted_ci_choices;
use super::merging::weigh_merges;
use super::pull_request_feedback::forget_unlisted_choices;

#[derive(Default)]
struct PageReadings {
    pull_requests: HashMap<WorktreeId, PullRequestPageReading>,
    ci_runs: HashMap<WorktreeId, CiPageReading>,
}

impl Global for PageReadings {}

pub(crate) fn hear_page(worktree: PathBuf, reading: PullRequestPageReading, cx: &mut App) {
    cx.default_global::<PageReadings>()
        .pull_requests
        .insert(worktree.clone(), reading);
    forget_unlisted_choices(&worktree, cx);
    weigh_merges(cx);
}

pub(crate) fn hear_ci_page(worktree: PathBuf, reading: CiPageReading, cx: &mut App) {
    cx.default_global::<PageReadings>()
        .ci_runs
        .insert(worktree.clone(), reading);
    forget_unlisted_ci_choices(&worktree, cx);
}

pub(crate) fn forget_pages_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    let readings = cx.default_global::<PageReadings>();
    readings
        .pull_requests
        .retain(|worktree, _| is_listed(worktree));
    readings.ci_runs.retain(|worktree, _| is_listed(worktree));
    weigh_merges(cx);
}

fn page_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PullRequestPageReading> {
    cx.try_global::<PageReadings>()?
        .pull_requests
        .get(worktree.id())
}

/// `None` for an earlier head's, which say nothing of this one's.
pub(super) fn checks_of<'a>(
    pull_request: &PullRequest,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a PullRequestChecks> {
    let checks = page_of(worktree, cx)?.checks.as_ref();
    checks.filter(|it| it.are_of(pull_request))
}

/// `None` for a settled pull request, though a read before it settled is kept.
pub(super) fn threads_of<'a>(
    pull_request: &PullRequest,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a ReviewThreads> {
    let threads = page_of(worktree, cx)?.threads.as_ref();
    threads.filter(|it| !pull_request.state.is_settled() && it.pull_request == pull_request.number)
}

fn ci_page_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a CiPageReading> {
    cx.try_global::<PageReadings>()?.ci_runs.get(worktree.id())
}

/// Perhaps of the branch the worktree followed before.
pub(super) fn ci_history_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a CiRunHistory> {
    ci_page_of(worktree, cx)?.history.as_ref()
}

/// `None` until read, as the page can hear of a run before its jobs.
pub(super) fn details_of<'a>(
    run: &CiRun,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a CiRunDetails> {
    ci_page_of(worktree, cx)?.details_of(&run.id)
}

/// Those last read of the run, none before it is read.
pub(crate) fn workflows_of<'a>(run: &CiRun, worktree: &Worktree, cx: &'a App) -> &'a [CiWorkflow] {
    details_of(run, worktree, cx)
        .and_then(|it| it.workflows.as_deref())
        .unwrap_or_default()
}

/// `None` for a run that has not ended failed: one kept from before a rerun
/// tells of the attempt before.
pub(crate) fn failure_report_of<'a>(
    run: &CiRun,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a CiFailureReport> {
    let details = details_of(run, worktree, cx)?;
    details.report.as_ref().filter(|_| run.has_failure_report())
}
