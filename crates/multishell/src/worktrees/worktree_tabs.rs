//! What each worktree's tabs come to, for the sidebar, the quick switcher and the helper.

use std::collections::{BTreeSet, HashMap};

use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::SessionState;

/// What the helper and the sidebar read of one worktree's tabs: `worktrees
/// list` counts tabs of every kind, the sidebar's badge counts panes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorktreeTabs {
    pub(crate) tab_count: usize,
    pub(crate) terminal_count: usize,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_in_view: bool,
}

/// Worktrees with a terminal or a reported state, which the sort can put first.
pub(crate) fn active_worktrees(tabs: &HashMap<WorktreeId, WorktreeTabs>) -> BTreeSet<WorktreeId> {
    tabs.iter()
        .filter(|(_, tabs)| tabs.terminal_count > 0 || tabs.state.is_some())
        .map(|(id, _)| id.clone())
        .collect()
}

/// What each listed worktree's tabs come to, `state_of` giving the most
/// urgent state of its panes. One pass over the tabs, as the sidebar asks each frame.
pub(crate) fn tabs_by_worktree(
    workspace: &SavedWorkspace,
    in_view: Option<&WorktreeId>,
    state_of: impl Fn(&WorktreeId, &[PaneId]) -> Option<SessionState>,
) -> HashMap<WorktreeId, WorktreeTabs> {
    let mut sessions: HashMap<&WorktreeId, Vec<PaneId>> = HashMap::new();
    for session in &workspace.sessions {
        sessions
            .entry(&session.worktree_id)
            .or_default()
            .push(session.id);
    }
    let mut tab_counts: HashMap<&WorktreeId, usize> = HashMap::new();
    for group in &workspace.tab_groups {
        *tab_counts.entry(&group.worktree_id).or_default() +=
            workspace.tabs_in_group(group.id).len();
    }
    workspace
        .worktrees
        .iter()
        .map(|worktree| {
            let id = worktree.id();
            let panes = sessions.get(id).map_or(&[][..], Vec::as_slice);
            let tabs = WorktreeTabs {
                tab_count: tab_counts.get(id).copied().unwrap_or_default(),
                terminal_count: panes.len(),
                state: state_of(id, panes),
                is_in_view: in_view == Some(id),
            };
            (id.clone(), tabs)
        })
        .collect()
}
