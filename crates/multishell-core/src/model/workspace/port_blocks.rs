use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use super::Workspace;
use crate::model::port_block::first_port;
use crate::model::worktree::{Worktree, WorktreeId};

impl Workspace {
    /// What `MULTISHELL_PORT` says in the worktree, its block's first port, or
    /// `None` with no block or one the settings moved past the last port.
    pub fn port_of(&self, worktree: &Path) -> Option<i64> {
        let index = *self.port_blocks.get(worktree)?;
        first_port(index, self.port_block_start, self.port_block_size)
    }

    /// Worktrees with shells but no port, which the app warns about; a path
    /// two projects list is one worktree and takes one block.
    pub fn worktrees_without_ports(&self) -> Vec<&Worktree> {
        let mut seen = HashSet::new();
        self.worktrees
            .iter()
            .filter(|worktree| !worktree.is_bare && self.port_of(worktree.id()).is_none())
            .filter(|worktree| seen.insert(worktree.id()))
            .collect()
    }

    /// Drops a bare repository's block, having no shells to give a port to,
    /// and moves every other worktree without a port to the lowest free block
    /// not `avoiding`.
    pub(crate) fn settle_port_blocks(&mut self, avoiding: &BTreeSet<i64>) {
        for worktree in self.worktrees.iter().filter(|it| it.is_bare) {
            self.port_blocks.remove(worktree.id());
        }
        let mut taken: BTreeSet<i64> = self.port_blocks.values().copied().collect();
        taken.extend(avoiding);
        let waiting: Vec<WorktreeId> = self
            .worktrees_without_ports()
            .into_iter()
            .map(|worktree| worktree.id().clone())
            .collect();
        let mut next = 0;
        for id in waiting {
            while taken.contains(&next) {
                next += 1;
            }
            // Each later block ends further on, so none of them fits either.
            if first_port(next, self.port_block_start, self.port_block_size).is_none() {
                return;
            }
            self.port_blocks.insert(id, next);
            taken.insert(next);
        }
    }
}
