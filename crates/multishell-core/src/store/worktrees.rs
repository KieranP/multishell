//! The changes to a project's worktrees: git's list put in place, the
//! selection, and the names and hiding the user gives them.

use std::collections::BTreeSet;
use std::path::Path;

use super::{WorkspaceStore, discard_worktree};
use crate::model::worktree::{Worktree, WorktreeId};

impl WorkspaceStore {
    /// Git's list in place of the project's, keeping `removing` ones for their
    /// last hook; answers the ids dropped with their tabs, names and ports.
    pub fn replace_worktrees(
        &mut self,
        discovered: Vec<Worktree>,
        project: &Path,
        removing: &BTreeSet<WorktreeId>,
    ) -> Vec<WorktreeId> {
        if self.workspace.project(project).is_none() {
            return Vec::new();
        }
        let listed: BTreeSet<&WorktreeId> = discovered.iter().map(Worktree::id).collect();
        let still_removing: Vec<Worktree> = self
            .workspace
            .worktrees_of(project)
            .filter(|it| removing.contains(it.id()) && !listed.contains(it.id()))
            .cloned()
            .collect();
        let ours: BTreeSet<WorktreeId> = self
            .workspace
            .worktrees_of(project)
            .map(|it| it.id().clone())
            .collect();
        let added_again: Vec<WorktreeId> = ours
            .iter()
            .filter(|id| self.kept_past_their_record.contains(*id) && listed.contains(id))
            .cloned()
            .collect();
        self.kept_past_their_record.retain(|id| !ours.contains(id));
        self.kept_past_their_record
            .extend(still_removing.iter().map(|it| it.id().clone()));
        self.removal_hook_blocks
            .retain(|id, _| removing.contains(id));
        self.leave_blocks_to_removal_hooks(added_again);
        // The state file keys a worktree's port, tabs and name by its path as
        // JSON text, as Swift's did, so one that is not UTF-8 failed every save.
        let fresh: Vec<Worktree> = discovered
            .into_iter()
            .filter(|it| it.id().to_str().is_some())
            .chain(still_removing)
            .map(|it| self.keeping_known_creation_date(it))
            .collect();
        let current: Vec<&Worktree> = self.workspace.worktrees_of(project).collect();
        if current.len() == fresh.len() && current.iter().zip(&fresh).all(|(a, b)| *a == b) {
            return Vec::new();
        }
        let survivors: BTreeSet<WorktreeId> = fresh.iter().map(|it| it.id().clone()).collect();
        let gone: Vec<WorktreeId> = current
            .iter()
            .map(|it| it.id().clone())
            .filter(|id| !survivors.contains(id))
            .collect();
        let discarded = gone
            .into_iter()
            .filter(|id| discard_worktree(&mut self.workspace, id, project))
            .collect();
        self.workspace
            .worktrees
            .retain(|worktree| worktree.project_id != project);
        self.workspace.worktrees.extend(fresh);
        self.settle_port_blocks();
        discarded
    }

    /// Each takes a fresh block, never the one its removal's hook may be
    /// stopping servers on.
    fn leave_blocks_to_removal_hooks(&mut self, added_again: Vec<WorktreeId>) {
        if added_again.is_empty() {
            return;
        }
        for id in added_again {
            if let Some(block) = self.workspace.port_blocks.remove(&id) {
                self.removal_hook_blocks.insert(id, block);
            }
        }
        self.settle_port_blocks();
    }

    /// A date once read survives a stat that could not answer, or a blinking
    /// volume moves the row to the end of the created order and back.
    fn keeping_known_creation_date(&self, mut worktree: Worktree) -> Worktree {
        if worktree.created_at.is_none() {
            worktree.created_at = self
                .workspace
                .worktree(worktree.id())
                .and_then(|known| known.created_at);
        }
        worktree
    }

    /// Nothing changes for a worktree a refresh dropped before the click landed.
    pub fn select_worktree(&mut self, id: Option<&Path>) {
        match id {
            None => self.workspace.selected_worktree_id = None,
            Some(id) if self.workspace.worktree(id).is_some() => {
                self.workspace.selected_worktree_id = Some(id.to_path_buf());
            }
            Some(_) => {}
        }
    }

    /// Selects the worktree and expands its project, so its row shows: for a
    /// banner or a board card that points at it.
    pub fn reveal_worktree(&mut self, id: &Path) {
        let Some(project) = self.workspace.worktree(id).map(|it| it.project_id.clone()) else {
            return;
        };
        self.select_worktree(Some(id));
        self.set_expanded(&project, true);
    }

    /// The user's own name for a worktree, on one line as an agent's command
    /// reads it. Blank clears it, so the branch takes over again.
    pub fn set_custom_name(&mut self, id: &Path, name: Option<&str>) {
        if self.workspace.worktree(id).is_none() {
            return;
        }
        let one_line = name
            .map(|it| it.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|it| !it.is_empty());
        match one_line {
            Some(name) => self
                .workspace
                .custom_worktree_names
                .insert(id.to_path_buf(), name),
            None => self.workspace.custom_worktree_names.remove(id),
        };
    }

    /// Into its project's Hidden section or back out; the main worktree stays
    /// out, so every project keeps a row.
    pub fn set_hidden(&mut self, id: &Path, is_hidden: bool) {
        if !self
            .workspace
            .worktree(id)
            .is_some_and(Worktree::is_hideable)
        {
            return;
        }
        if is_hidden {
            self.workspace.hidden_worktree_ids.insert(id.to_path_buf());
        } else {
            self.workspace.hidden_worktree_ids.remove(id);
        }
    }
}
