//! The checks and review threads the panel's pull request page last heard of
//! each worktree. See Docs/design/services/marks-and-pages.md.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, Global};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{PullRequest, PullRequestChecks, PullRequestPageReading, ReviewThreads};

use super::merging::weigh_merges;

#[derive(Default)]
struct PageReadings(HashMap<WorktreeId, PullRequestPageReading>);

impl Global for PageReadings {}

pub(crate) fn hear_page(worktree: PathBuf, reading: PullRequestPageReading, cx: &mut App) {
    cx.default_global::<PageReadings>()
        .0
        .insert(worktree, reading);
    weigh_merges(cx);
}

pub(crate) fn forget_pages_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    cx.default_global::<PageReadings>()
        .0
        .retain(|worktree, _| is_listed(worktree));
    weigh_merges(cx);
}

fn page_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PullRequestPageReading> {
    cx.try_global::<PageReadings>()?.0.get(worktree.id())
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
