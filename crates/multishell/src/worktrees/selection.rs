//! When a newly selected worktree gets its tab area and first tab.

use multishell_core::model::worktree::WorktreeId;

/// The last selection settled, so each new one settles once.
#[derive(Default)]
pub(crate) struct SettledSelection {
    last: Option<WorktreeId>,
}

impl SettledSelection {
    /// The worktree to warm now: the selection where it is new since the last
    /// settled, and no stage is running on it.
    pub(crate) fn take(
        &mut self,
        selected: Option<&WorktreeId>,
        is_staged: bool,
    ) -> Option<WorktreeId> {
        // A stage's end settles it, so it is not yet the last settled.
        if is_staged || selected == self.last.as_ref() {
            return None;
        }
        self.last = selected.cloned();
        selected.cloned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_selection_made_during_its_stage_settles_once_the_stage_ends() {
        let mut settled = SettledSelection::default();
        let worktree = PathBuf::from("/code/widgets-new");

        assert_eq!(settled.take(Some(&worktree), true), None);
        assert_eq!(settled.take(Some(&worktree), false), Some(worktree.clone()));
        assert_eq!(settled.take(Some(&worktree), false), None);
    }
}
