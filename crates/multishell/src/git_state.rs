//! What git says of each worktree row, as this machine's daemon watches and
//! reports it: status, the default branch, last commits and merges. See
//! Docs/design/worktrees/watching-and-status-reads.md.

mod badge;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{
    Client, DefaultBranchName, GitStateEvent, GitWatchOrder, MergeState, StatusCounting,
    WatchedProject, WatchedWorktree, WorktreeStatus,
};

pub(crate) use badge::{
    GitBadge, GitBadgeForm, GitBadgePart, RowBadgeFit, is_certainly_merged, removal_note,
    row_badge_fit, shows_merged_badge, status_summary,
};

use crate::hosts::Hosts;
use crate::projects;
use crate::workspace_state::{WorkspaceState, saved_workspace};
use crate::worktrees;

#[derive(Default)]
pub(crate) struct GitState {
    statuses: HashMap<PathBuf, WorktreeStatus>,
    default_branches: HashMap<ProjectId, DefaultBranchName>,
    last_commits: HashMap<ProjectId, HashMap<String, i64>>,
    merges: HashMap<ProjectId, HashMap<String, MergeState>>,
    is_frontmost: bool,
    /// A shot or a script driving the helper reads as a window in front.
    is_always_frontmost: bool,
    sent: Option<GitWatchOrder>,
}

impl Global for GitState {}

/// Hears the local daemon's watch, and sends it what to watch each time the
/// workspace or the window's place in front changes.
pub(crate) fn start(is_always_frontmost: bool, cx: &mut App) {
    let Some(client) = Hosts::local(cx) else {
        return;
    };
    cx.set_global(GitState {
        is_always_frontmost,
        ..GitState::default()
    });
    hear(&client, cx);
    cx.observe_global::<WorkspaceState>(send_order).detach();
    send_order(cx);
}

/// Whether a window of the app is the one in front.
pub(crate) fn set_frontmost(is_frontmost: bool, cx: &mut App) {
    if let Some(state) = cx.try_global::<GitState>()
        && state.is_frontmost != is_frontmost
    {
        cx.global_mut::<GitState>().is_frontmost = is_frontmost;
        send_order(cx);
    }
}

fn hear(client: &Client, cx: &mut App) {
    let mut events = client.git_state_events();
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            cx.update(|cx| take_event(event, cx));
        }
    })
    .detach();
}

fn take_event(event: GitStateEvent, cx: &mut App) {
    if !cx.has_global::<GitState>() {
        return;
    }
    match event {
        GitStateEvent::Status { worktree, status } => {
            cx.global_mut::<GitState>()
                .statuses
                .insert(worktree, status);
        }
        GitStateEvent::Branches {
            project,
            default_branch,
            last_commits,
        } => {
            let state = cx.global_mut::<GitState>();
            match default_branch {
                Some(name) => state.default_branches.insert(project.clone(), name),
                None => state.default_branches.remove(&project),
            };
            state.last_commits.insert(project, last_commits);
        }
        GitStateEvent::Merges { project, states } => {
            cx.global_mut::<GitState>().merges.insert(project, states);
        }
        GitStateEvent::ProjectPresence {
            project,
            is_missing,
        } => {
            let came_back = projects::set_missing(&project, is_missing, cx);
            if came_back {
                worktrees::refresh_project(project, cx).detach();
            }
        }
        GitStateEvent::WorktreesChanged { project } => {
            worktrees::refresh_project(project, cx).detach();
        }
    }
    cx.refresh_windows();
}

fn send_order(cx: &mut App) {
    let (Some(state), Some(workspace), Some(client)) = (
        cx.try_global::<GitState>(),
        saved_workspace(cx),
        Hosts::local(cx),
    ) else {
        return;
    };
    let order = watch_order(workspace, state.is_frontmost || state.is_always_frontmost);
    if state.sent.as_ref() == Some(&order) {
        return;
    }
    client.watch_git(order.clone());
    cx.global_mut::<GitState>().sent = Some(order);
}

/// Every project on this machine and its worktrees; a row is wanted where
/// the sidebar shows it, it is selected, or a checkout there would move it.
fn watch_order(workspace: &SavedWorkspace, is_frontmost: bool) -> GitWatchOrder {
    let selected = workspace.selected_worktree_id.as_ref();
    let projects = workspace
        .projects
        .iter()
        .filter(|project| project.host.is_none())
        .map(|project| WatchedProject {
            folder: project.id().clone(),
            default_branch_override: project.settings.default_branch.clone(),
            worktrees: workspace
                .worktrees_of(project.id())
                .map(|worktree| WatchedWorktree {
                    folder: worktree.id().clone(),
                    branch: worktree.branch.clone(),
                    is_primary: worktree.is_primary,
                    is_bare: worktree.is_bare,
                    is_wanted: worktree.is_primary
                        || selected == Some(worktree.id())
                        || (project.is_expanded
                            && !workspace.hidden_worktree_ids.contains(worktree.id())),
                })
                .collect(),
        })
        .collect();
    GitWatchOrder {
        projects,
        counting: StatusCounting {
            indicator: workspace.git_status_indicator,
            algorithm: workspace.diff_algorithm,
        },
        is_frontmost,
    }
}

/// Its last status, `None` until git has answered.
pub(crate) fn status_of<'a>(worktree: &Path, cx: &'a App) -> Option<&'a WorktreeStatus> {
    cx.try_global::<GitState>()?.statuses.get(worktree)
}

/// The project's default branch as git's scan resolved it, the setting
/// included; `None` until the first scan, when main and master stand in.
pub(crate) fn trunk_of<'a>(project: &Path, cx: &'a App) -> Option<&'a str> {
    let state = cx.try_global::<GitState>()?;
    Some(&state.default_branches.get(project)?.name_without_remote)
}

/// Its verdict, for a worktree the badge could ever apply to.
pub(crate) fn merge_state_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a MergeState> {
    if !badge::merge_badge_applies(worktree, trunk_of(&worktree.project_id, cx)) {
        return None;
    }
    cx.try_global::<GitState>()?
        .merges
        .get(&worktree.project_id)?
        .get(worktree.branch.as_ref()?)
}

/// Seconds since the epoch of its branch's last commit.
pub(crate) fn last_commit_of(worktree: &Worktree, cx: &App) -> Option<i64> {
    let state = cx.try_global::<GitState>()?;
    let commits = state.last_commits.get(&worktree.project_id)?;
    commits.get(worktree.branch.as_ref()?).copied()
}

/// Reads its status now, past the pace, as `worktrees show` does; `false`
/// where git did not answer.
pub(crate) async fn read_status_now(
    worktree: PathBuf,
    client: Client,
    cx: &mut gpui::AsyncApp,
) -> bool {
    let Ok(Some(status)) = client.read_status(worktree.clone()).await else {
        return false;
    };
    cx.update(|cx| {
        if cx.has_global::<GitState>() {
            cx.global_mut::<GitState>()
                .statuses
                .insert(worktree, status);
            cx.refresh_windows();
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::Project;

    use super::*;

    fn worktree(folder: &str, project: &Project, is_primary: bool) -> Worktree {
        let mut worktree = Worktree::new(Path::new(folder), project.id().clone(), "a".to_owned());
        worktree.is_primary = is_primary;
        worktree.branch = Some(folder.rsplit('/').next().unwrap().to_owned());
        worktree
    }

    #[test]
    fn a_collapsed_projects_rows_are_wanted_only_where_primary_or_selected() {
        let mut collapsed = Project::new(Path::new("/code/widgets"));
        collapsed.is_expanded = false;
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![
                worktree("/code/widgets", &collapsed, true),
                worktree("/code/widgets-feat", &collapsed, false),
                worktree("/code/widgets-fix", &collapsed, false),
                worktree("/code/site-docs", &open, false),
            ],
            selected_worktree_id: Some(PathBuf::from("/code/widgets-fix")),
            projects: vec![collapsed, open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(&workspace, true);

        let wanted: Vec<(&Path, bool)> = order
            .projects
            .iter()
            .flat_map(|project| &project.worktrees)
            .map(|it| (it.folder.as_path(), it.is_wanted))
            .collect();
        assert_eq!(
            wanted,
            [
                (Path::new("/code/widgets"), true),
                (Path::new("/code/widgets-feat"), false),
                (Path::new("/code/widgets-fix"), true),
                (Path::new("/code/site-docs"), true),
            ]
        );
        assert!(order.is_frontmost);
    }

    #[test]
    fn a_hidden_row_is_not_wanted_though_its_project_is_open() {
        let open = Project::new(Path::new("/code/site"));
        let workspace = SavedWorkspace {
            worktrees: vec![worktree("/code/site-old", &open, false)],
            hidden_worktree_ids: [PathBuf::from("/code/site-old")].into(),
            projects: vec![open],
            ..SavedWorkspace::default()
        };

        let order = watch_order(&workspace, true);

        assert!(!order.projects[0].worktrees[0].is_wanted);
    }

    #[test]
    fn a_project_on_another_host_is_not_watched_here() {
        let mut remote = Project::new(Path::new("/srv/api"));
        remote.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![remote, Project::new(Path::new("/code/site"))],
            ..SavedWorkspace::default()
        };

        let order = watch_order(&workspace, false);

        let folders: Vec<&Path> = order
            .projects
            .iter()
            .map(|it| it.folder.as_path())
            .collect();
        assert_eq!(folders, [Path::new("/code/site")]);
    }
}
