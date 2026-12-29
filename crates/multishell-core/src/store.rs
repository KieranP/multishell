//! The workspace loaded from the state file and saved back in order, never over state that
//! could not be read. Every change goes through a method here, which says if a save is due.

mod agent_sessions;
mod broken_file_backup;
mod owed_closes;
mod read_failure;
mod review_file;
mod save_order;
mod settings;
mod shared_settings_file;
mod state_file;
mod tabs;
mod worktrees;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

pub use read_failure::ReadFailure;
pub use review_file::{ReviewFile, ReviewSaveError, UnreadableReviewFile};
use save_order::SaveTicket;
pub use shared_settings_file::{read_shared_settings_text, write_shared_settings_text};
pub use state_file::{LoadError, SaveError, StateFile};

use crate::model::project::{Project, ProjectId};
use crate::model::settings::{ChangeScope, FileTabLayout, FileTabRendering, WorktreeSortOrder};
use crate::model::workspace::SavedWorkspace;
use crate::model::worktree::WorktreeId;
use crate::shared::files_panel::FilesPanelMode;
use crate::shared::layout::ProjectPlacement;
use owed_closes::end_sessions;

#[derive(Debug)]
pub struct WorkspaceStore {
    workspace: SavedWorkspace,
    file: Arc<StateFile>,
    /// Set where unread state is still on disk: saving the empty workspace
    /// over it deletes the user's sidebar.
    refuses_to_save: bool,
    /// Rows kept for a removal after git dropped their record. One git lists
    /// again was added again outside the app.
    kept_past_their_record: BTreeSet<WorktreeId>,
    /// The block each such row's removal hook still runs with, given to no
    /// worktree until that removal ends.
    removal_hook_blocks: BTreeMap<WorktreeId, i64>,
}

impl WorkspaceStore {
    /// The state saved in `file`. The error is returned beside the store, not
    /// instead of it, so the app still starts and can say what happened.
    pub fn restored_from(file: StateFile) -> (WorkspaceStore, Option<LoadError>) {
        match file.load() {
            Ok(mut workspace) => {
                workspace.repair();
                workspace.forget_retired_agents();
                (WorkspaceStore::new(workspace, file), None)
            }
            Err(error) => {
                // A linked file set aside is still at the path, copied rather than moved.
                let is_set_aside = matches!(error, LoadError::Unreadable { .. });
                let mut store = WorkspaceStore::new(SavedWorkspace::default(), file);
                store.refuses_to_save = !is_set_aside
                    && (store.file.may_be_on_disk() || store.file.dangling_link().is_some());
                (store, Some(error))
            }
        }
    }

    fn new(workspace: SavedWorkspace, file: StateFile) -> WorkspaceStore {
        WorkspaceStore {
            workspace,
            file: Arc::new(file),
            refuses_to_save: false,
            kept_past_their_record: BTreeSet::new(),
            removal_hook_blocks: BTreeMap::new(),
        }
    }

    pub fn workspace(&self) -> &SavedWorkspace {
        &self.workspace
    }

    pub fn state_file(&self) -> &Path {
        self.file.path()
    }

    /// A file the user moved away is no longer in the way, so saving resumes,
    /// as it does for a link removed; a target come back waits for relaunch.
    fn refuses_to_save(&mut self) -> bool {
        if self.refuses_to_save
            && !self.file.may_be_on_disk()
            && self.file.dangling_link().is_none()
        {
            self.refuses_to_save = false;
        }
        self.refuses_to_save
    }

    /// A save to run off the UI thread; `None`, silently, where saving is refused: the failed
    /// load already said the state could not be read, and each change would say it again.
    pub fn prepare_save(&mut self) -> Option<WorkspaceSave> {
        if self.refuses_to_save() {
            return None;
        }
        Some(WorkspaceSave {
            workspace: self.workspace.clone(),
            ticket: self.file.issue_ticket(),
            file: Arc::clone(&self.file),
        })
    }

    /// The quit save, on the calling thread, landing after whatever is in
    /// flight through the same order.
    pub fn save(&mut self) -> Result<(), SaveError> {
        if self.refuses_to_save() {
            return Ok(());
        }
        self.file.save(&self.workspace).map(drop)
    }

    /// Adds a project at `folder` on `host`, `None` for this machine, unless
    /// one is at that path on any host, as a project's id is its path alone.
    pub fn add_project(&mut self, folder: &Path, host: Option<&str>) -> bool {
        let mut project = Project::new(folder);
        project.host = host.map(str::to_owned);
        if self.workspace.project(project.id()).is_some() {
            return false;
        }
        self.workspace.projects.push(project);
        true
    }

    /// Drops the project and every worktree only it lists, with their tabs,
    /// names and ports; the ids of those worktrees, for the caller's own state.
    pub fn remove_project(&mut self, id: &ProjectId) -> Vec<WorktreeId> {
        let mut discarded: Vec<WorktreeId> = self
            .workspace
            .worktrees_of(id)
            .map(|worktree| worktree.id().clone())
            .collect();
        discarded.retain(|worktree| discard_worktree(&mut self.workspace, worktree, id));
        self.workspace.projects.retain(|project| project.id() != id);
        for id in &discarded {
            self.kept_past_their_record.remove(id);
            self.removal_hook_blocks.remove(id);
        }
        self.settle_port_blocks();
        discarded
    }

    fn settle_port_blocks(&mut self) {
        let held_by_hooks = self.removal_hook_blocks.values().copied().collect();
        self.workspace.settle_port_blocks(&held_by_hooks);
    }

    /// Puts `moving` above or below `anchor`, as a drop on that side of its
    /// block does. Nothing moves where either is unknown or they are one.
    pub fn move_project(
        &mut self,
        moving: &ProjectId,
        placement: ProjectPlacement,
        anchor: &ProjectId,
    ) {
        let projects = &mut self.workspace.projects;
        let position = |id: &ProjectId| projects.iter().position(|project| project.id() == id);
        let (Some(from), Some(target)) = (position(moving), position(anchor)) else {
            return;
        };
        if from == target {
            return;
        }
        let destination = match placement {
            ProjectPlacement::Above => target,
            ProjectPlacement::Below => target + 1,
        };
        let project = projects.remove(from);
        projects.insert(
            if destination > from {
                destination - 1
            } else {
                destination
            },
            project,
        );
    }

    /// Whether the project's worktrees show under its row; the chevron's flag.
    pub fn set_expanded(&mut self, id: &ProjectId, is_expanded: bool) {
        if let Some(project) = self.project_mut(id) {
            project.is_expanded = is_expanded;
        }
    }

    fn project_mut(&mut self, id: &ProjectId) -> Option<&mut Project> {
        self.workspace.projects.iter_mut().find(|it| it.id() == id)
    }

    /// The theme the window is drawn in, by id; a theme no longer installed
    /// is kept, and the app draws its fallback.
    pub fn set_theme_id(&mut self, id: &str) {
        id.clone_into(&mut self.workspace.appearance.theme_id);
    }

    /// The sidebar's worktree order, which a project's own setting overrides.
    pub fn set_worktree_sort_order(&mut self, order: WorktreeSortOrder) {
        self.workspace.worktree_sort_order = order;
    }

    /// Whether worktrees with a shell at work or waiting are listed first.
    pub fn set_shows_active_worktrees_first(&mut self, shows: bool) {
        self.workspace.shows_active_worktrees_first = shows;
    }

    /// The Agents Dashboard's one filter, kept for the next launch.
    pub fn set_shows_all_terminals(&mut self, shows: bool) {
        self.workspace.shows_all_terminals = shows;
    }

    pub fn set_shows_files_panel(&mut self, shows: bool) {
        self.workspace.shows_files_panel = shows;
    }

    pub fn set_files_panel_mode(&mut self, mode: FilesPanelMode) {
        self.workspace.files_panel_mode = mode;
    }

    pub fn set_change_scope(&mut self, scope: ChangeScope) {
        self.workspace.change_scope = scope;
    }

    /// Unified or Split, one choice for every file tab, so the next file
    /// opens as the last was read.
    pub fn set_file_tab_layout(&mut self, layout: FileTabLayout) {
        self.workspace.file_tab_layout = layout;
    }

    /// Source or Rendered, one choice for every Markdown and SVG tab.
    pub fn set_file_tab_rendering(&mut self, rendering: FileTabRendering) {
        self.workspace.file_tab_rendering = rendering;
    }

    /// Show Hidden Files: what git ignores listed greyed in the Files panel.
    pub fn set_shows_ignored_files(&mut self, shows: bool) {
        self.workspace.shows_ignored_files = shows;
    }
}

/// Drops `project`'s record of the worktree, and the worktree's tabs, name and
/// port with it unless another project lists the same path; whether they went.
fn discard_worktree(workspace: &mut SavedWorkspace, id: &WorktreeId, project: &ProjectId) -> bool {
    workspace
        .worktrees
        .retain(|worktree| !(worktree.id() == id && worktree.project_id == *project));
    // Paths are ids, and a repository copied with `cp -R` lists its original's worktrees.
    if workspace.worktree(id).is_some() {
        return false;
    }
    workspace.custom_worktree_names.remove(id);
    workspace.hidden_worktree_ids.remove(id);
    workspace.port_blocks.remove(id);
    workspace.tabs.retain(|tab| tab.worktree_id != *id);
    workspace.file_tabs.retain(|tab| tab.worktree_id != *id);
    workspace
        .all_changes_tabs
        .retain(|tab| tab.worktree_id != *id);
    workspace
        .tab_groups
        .retain(|group| group.worktree_id != *id);
    let host = workspace.project(project).and_then(|it| it.host.clone());
    end_sessions(workspace, host.as_deref(), |it| it.worktree_id == *id);
    workspace.focused_group_by_worktree.remove(id);
    if workspace.selected_worktree_id.as_deref() == Some(id) {
        workspace.selected_worktree_id = None;
    }
    true
}

/// One save: the workspace as it stood and where it goes, ready to write on
/// any thread. Its ticket keeps saves landing in the order they were asked.
#[derive(Debug)]
pub struct WorkspaceSave {
    workspace: SavedWorkspace,
    file: Arc<StateFile>,
    ticket: SaveTicket,
}

impl WorkspaceSave {
    /// The bytes written, `None` where a later save landed first.
    pub fn write(self) -> Result<Option<usize>, SaveError> {
        self.file.save_as(&self.workspace, &self.ticket)
    }
}

#[cfg(test)]
mod tests;
