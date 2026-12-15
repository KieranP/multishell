//! Which of a project's worktree lists may land: one begun before a list
//! that has already landed would drop the worktrees that list added.

use std::collections::HashMap;

use gpui::{Global, Task};
use multishell_core::model::project::ProjectId;

#[derive(Default)]
pub(super) struct WorktreeListReads {
    begun: u64,
    landed: HashMap<ProjectId, u64>,
    /// One per project with a worktree git is still checking out.
    pub(super) unfinished_add_rereads: HashMap<ProjectId, Task<()>>,
}

impl Global for WorktreeListReads {}

impl WorktreeListReads {
    /// A serial for a list about to be asked for.
    pub(super) fn begin(&mut self) -> u64 {
        self.begun += 1;
        self.begun
    }

    /// `false` where a list of `project` begun later has landed first.
    pub(super) fn lands(&mut self, project: &ProjectId, serial: u64) -> bool {
        if self
            .landed
            .get(project)
            .is_some_and(|landed| *landed > serial)
        {
            return false;
        }
        self.landed.insert(project.clone(), serial);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_begun_first_but_answered_last_does_not_land() {
        let mut reads = WorktreeListReads::default();
        let project = ProjectId::from("/code/widgets");
        let older = reads.begin();
        let newer = reads.begin();

        assert!(reads.lands(&project, newer));
        assert!(!reads.lands(&project, older));
    }

    #[test]
    fn lists_answered_in_order_each_land_and_projects_do_not_hold_each_other_back() {
        let mut reads = WorktreeListReads::default();
        let widgets = ProjectId::from("/code/widgets");
        let first = reads.begin();
        let site = reads.begin();
        let second = reads.begin();

        assert!(reads.lands(&widgets, first));
        assert!(reads.lands(&widgets, second));
        assert!(reads.lands(&ProjectId::from("/code/site"), site));
    }
}
