//! A worktree for a test, and what the test says git found, heard as a daemon's own events are.

use std::collections::HashMap;
use std::path::Path;

use gpui::App;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{GitStateEvent, GitWatchOrder};
use multishell_git::{DefaultBranch, MergeState, MergeVerdict, WorktreeStatus};
use tokio::sync::mpsc::UnboundedReceiver;

use super::heard_events::{hear, take_event};
use super::{GitState, branch_tip_of};

pub(super) fn worktree(folder: &str, project: &Project, is_primary: bool) -> Worktree {
    let mut worktree = Worktree::new(Path::new(folder), project.id().clone(), "a".to_owned());
    worktree.is_primary = is_primary;
    worktree.branch = Some(folder.rsplit('/').next().unwrap().to_owned());
    worktree
}

pub(crate) fn order_for_test(cx: &App) -> &GitWatchOrder {
    &cx.global::<GitState>().sent[&None]
}

pub(crate) fn hear_status_for_test(worktree: WorktreeId, status: WorktreeStatus, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        cx.set_global(GitState::default());
    }
    take_event(
        GitStateEvent::Status {
            worktree: worktree.to_path_buf(),
            status,
        },
        cx,
    );
}

/// Events as a daemon sends them, from now on.
pub(crate) fn hear_events_for_test(events: UnboundedReceiver<GitStateEvent>, cx: &mut App) {
    cx.default_global::<GitState>();
    hear(events, cx);
}

/// `short_name` as git prints it: `origin/main`, or `main` where no remote holds it.
pub(crate) fn default_branch_for_test(short_name: &str) -> DefaultBranch {
    let (folder, name_without_remote) = match short_name.split_once('/') {
        Some((_, branch)) => ("remotes", branch),
        None => ("heads", short_name),
    };
    DefaultBranch {
        short_name: short_name.to_owned(),
        name_without_remote: name_without_remote.to_owned(),
        tip: format!("tip-of-{short_name}"),
        full_name: format!("refs/{folder}/{short_name}"),
    }
}

pub(crate) fn hear_merge_for_test(worktree: &Worktree, state: MergeState, cx: &mut App) {
    let branch_tip = branch_tip_of(worktree, cx).unwrap_or_default().to_owned();
    cx.default_global::<GitState>();
    let verdict = MergeVerdict { state, branch_tip };
    let event = GitStateEvent::Merges {
        project: worktree.project_id.to_path_buf(),
        verdicts: worktree
            .branch
            .clone()
            .map(|it| (it, verdict))
            .into_iter()
            .collect(),
    };
    take_event(event, cx);
}

pub(crate) fn hear_default_branch_for_test(
    project: ProjectId,
    default_branch: Option<DefaultBranch>,
    cx: &mut App,
) {
    hear_branches_for_test(project, default_branch, &[], cx);
}

pub(crate) fn hear_branches_for_test(
    project: ProjectId,
    default_branch: Option<DefaultBranch>,
    tips: &[(&str, &str)],
    cx: &mut App,
) {
    cx.default_global::<GitState>();
    let event = GitStateEvent::Branches {
        project: project.to_path_buf(),
        detected_default_branch: default_branch
            .as_ref()
            .map(|it| it.name_without_remote.clone()),
        default_branch,
        last_commits: HashMap::new(),
        tips: tips
            .iter()
            .map(|(branch, tip)| ((*branch).to_owned(), (*tip).to_owned()))
            .collect(),
    };
    take_event(event, cx);
}
