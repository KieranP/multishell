//! What modules keep of a pane, a worktree or a project goes once the store no longer lists it, so
//! one made again at the same path starts with nothing.

use std::collections::HashSet;

use gpui::App;
use multishell_core::shared::id::PaneId;

use crate::agents;
use crate::git_state;
use crate::handoff::handoff_state::forget_handoffs_but;
use crate::quick_switcher::forget_recent_worktrees_but;
use crate::services;
use crate::shared_settings;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{forget_auto_renames_but, forget_base_updates_but};

pub(crate) fn forget_unlisted(cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let panes: HashSet<PaneId> = workspace.sessions.iter().map(|it| it.id).collect();
    let worktrees = workspace.worktree_ids();
    let projects = workspace.project_ids();
    agents::forget_panes_but(|pane| panes.contains(&pane), cx);
    agents::forget_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    forget_auto_renames_but(|worktree| worktrees.contains(worktree), cx);
    forget_base_updates_but(|worktree| worktrees.contains(worktree), cx);
    forget_handoffs_but(|worktree| worktrees.contains(worktree), cx);
    forget_recent_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    git_state::forget_worktrees_but(|worktree| worktrees.contains(worktree), cx);
    services::forget_pages_but(|worktree| worktrees.contains(worktree), cx);
    git_state::forget_projects_but(|project| projects.contains(project), cx);
    services::forget_projects_but(|project| projects.contains(project), cx);
    shared_settings::forget_projects_but(|project| projects.contains(project), cx);
}
