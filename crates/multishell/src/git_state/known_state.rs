//! What the rest of the app asks of the state git last reported.

use std::borrow::Cow;
use std::time::{Duration, SystemTime};

use gpui::App;
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_git::{
    ChangesSince, DefaultBranch, FileMarks, MergeEvidence, MergeState, MergeVerdict, WorktreeStatus,
};

use super::merged::{is_certainly_merged, merge_badge_applies};
use super::{FileMarksRead, GitState};
use crate::worktrees::is_being_made;
use crate::{projects, services};

/// Its last status, `None` until git has answered.
pub(crate) fn status_of<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a WorktreeStatus> {
    cx.try_global::<GitState>()?.statuses.get(worktree)
}

/// What moves as its files do, `None` until git has answered.
pub(crate) fn file_marks_of(worktree: &WorktreeId, cx: &App) -> Option<FileMarks> {
    cx.try_global::<FileMarksRead>()?.0.get(worktree).copied()
}

/// The project's default branch as git's scan resolved it, the setting
/// included; `None` until the first scan, when main and master stand in.
pub(crate) fn trunk_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a str> {
    Some(&default_branch_of(project, cx)?.name_without_remote)
}

/// The base the project's merges are measured against; `None` until a scan finds one.
pub(crate) fn default_branch_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a DefaultBranch> {
    let scan = cx.try_global::<GitState>()?.branch_scan(project)?;
    scan.default_branch.as_ref()
}

/// What a project's changes count from under `scope`; `None` under Branch while
/// it has no base, found or looked for.
pub(crate) fn changes_since(
    scope: ChangeScope,
    project: &ProjectId,
    cx: &App,
) -> Option<ChangesSince> {
    match scope {
        ChangeScope::Modified => Some(ChangesSince::Head),
        ChangeScope::Branch => {
            let base = default_branch_of(project, cx)?;
            Some(ChangesSince::BranchedFrom(base.full_name.clone()))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultBranchSearch<'a> {
    Looking,
    NoneFound,
    Found(&'a DefaultBranch),
}

/// None is found for a project whose folder is gone or that git cannot read,
/// as what its last scan found may be there no longer.
pub(crate) fn default_branch_search<'a>(
    project: &ProjectId,
    cx: &'a App,
) -> DefaultBranchSearch<'a> {
    if projects::is_unavailable(project, cx) {
        return DefaultBranchSearch::NoneFound;
    }
    let scanned = cx
        .try_global::<GitState>()
        .and_then(|state| state.branch_scan(project))
        .map(|scan| &scan.default_branch);
    match scanned {
        Some(Some(branch)) => DefaultBranchSearch::Found(branch),
        Some(None) => DefaultBranchSearch::NoneFound,
        None => DefaultBranchSearch::Looking,
    }
}

/// What detection alone found, whatever the override names; `None` while the
/// project is unavailable, as for `default_branch_search`.
pub(crate) fn detected_default_branch_of<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a str> {
    if projects::is_unavailable(project, cx) {
        return None;
    }
    let scan = cx.try_global::<GitState>()?.branch_scan(project)?;
    scan.detected_default_branch.as_deref()
}

/// Its verdict, for a worktree the badge could ever apply to. git's own proof
/// stands; a merged pull request is proof where git has none.
pub(crate) fn merge_state_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<Cow<'a, MergeState>> {
    let by_git = merge_verdict_of(worktree, cx).map(|it| &it.state);
    if is_certainly_merged(by_git) {
        return by_git.map(Cow::Borrowed);
    }
    let landed = services::landed_pull_request(worktree, cx);
    match landed.zip(default_branch_of(&worktree.project_id, cx)) {
        // Named as git names it, `origin/main`, not the host's `main`.
        Some((pull_request, trunk)) => Some(Cow::Owned(MergeState::Merged {
            evidence: MergeEvidence::PullRequest {
                number: pull_request.number,
            },
            into: trunk.short_name.clone(),
        })),
        None => by_git.map(Cow::Borrowed),
    }
}

/// git's own, whatever its branch or base has moved to since.
pub(crate) fn merge_verdict_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a MergeVerdict> {
    if is_being_made(worktree, cx)
        || !merge_badge_applies(worktree, trunk_of(&worktree.project_id, cx))
    {
        return None;
    }
    cx.try_global::<GitState>()?
        .branches
        .get(&worktree.project_id)?
        .merges
        .get(worktree.branch.as_ref()?)
}

/// Where its branch is now, which its listed `HEAD` says only at the next listing.
pub(crate) fn branch_tip_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a str> {
    let state = cx.try_global::<GitState>()?;
    let scan = state.branch_scan(&worktree.project_id)?;
    Some(scan.tips.get(worktree.branch.as_ref()?)?)
}

/// Seconds since the epoch of its branch's last commit.
pub(crate) fn last_commit_of(worktree: &Worktree, cx: &App) -> Option<i64> {
    let state = cx.try_global::<GitState>()?;
    let scan = state.branch_scan(&worktree.project_id)?;
    scan.last_commits.get(worktree.branch.as_ref()?).copied()
}

/// When its branch was last committed to, for the last-commit sort orders.
pub(crate) fn last_commit_time_of(worktree: &Worktree, cx: &App) -> Option<SystemTime> {
    let seconds = u64::try_from(last_commit_of(worktree, cx)?).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}
