//! The worktrees selected last, newest first, for the switcher's Recent
//! section and a project row's choice. Runtime only.

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;

use crate::unlisted::forget_gone;

/// More than Recent lists, so a project's last worktree is still known
/// after a run of others.
const RECENT_WORKTREES_KEPT: usize = 50;

#[derive(Default)]
struct RecentWorktrees(Vec<WorktreeId>);

impl Global for RecentWorktrees {}

impl RecentWorktrees {
    fn note(&mut self, worktree: &WorktreeId) {
        if self.0.first() == Some(worktree) {
            return;
        }
        self.0.retain(|it| it != worktree);
        self.0.insert(0, worktree.clone());
        self.0.truncate(RECENT_WORKTREES_KEPT);
    }
}

/// Called as the selection settles, whatever selected it.
pub(crate) fn note_selected(worktree: Option<&WorktreeId>, cx: &mut App) {
    if let Some(worktree) = worktree {
        cx.default_global::<RecentWorktrees>().note(worktree);
    }
}

/// One made again at a path starts out of the list.
pub(crate) fn forget_recent_worktrees_but(is_listed: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
    forget_gone(
        |recent: &RecentWorktrees| !recent.0.iter().all(&is_listed),
        |recent| recent.0.retain(&is_listed),
        cx,
    );
}

pub(crate) fn recent_worktrees(cx: &App) -> &[WorktreeId] {
    cx.try_global::<RecentWorktrees>()
        .map_or(&[], |recent| recent.0.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_selected_again_moves_to_the_front_and_the_oldest_falls_off() {
        let mut recent = RecentWorktrees::default();
        for n in 0..=RECENT_WORKTREES_KEPT {
            recent.note(&WorktreeId::new(format!("/{n}")));
        }
        assert_eq!(recent.0.len(), RECENT_WORKTREES_KEPT);
        assert!(!recent.0.contains(&WorktreeId::new("/0")));
        recent.note(&WorktreeId::new("/3"));
        assert_eq!(recent.0[0], WorktreeId::new("/3"));
        assert_eq!(recent.0.len(), RECENT_WORKTREES_KEPT);
    }
}
