//! What the Settings window and `config global set` change: the settings
//! every project follows, the look, and one project's own overrides.

use std::collections::BTreeSet;
use std::path::Path;

use super::WorkspaceStore;
use crate::model::port_block;
use crate::model::settings::{
    DiffAlgorithm, GitStatusIndicator, NotificationPreference, ProjectSettings, ShortcutOverrides,
    WorktreeSettings,
};
use crate::shared::agents::agent;

impl WorkspaceStore {
    pub fn set_project_settings(&mut self, id: &Path, settings: ProjectSettings) {
        if let Some(project) = self.workspace.projects.iter_mut().find(|it| it.id() == id) {
            project.settings = settings;
        }
    }

    pub fn set_terminal_font(&mut self, name: Option<&str>, size: f64) {
        let appearance = &mut self.workspace.appearance;
        appearance.terminal_font_name = name.map(str::to_owned);
        appearance.terminal_font_size = size;
    }

    pub fn set_ui_font(&mut self, name: Option<&str>, size: f64) {
        let appearance = &mut self.workspace.appearance;
        appearance.ui_font_name = name.map(str::to_owned);
        appearance.ui_font_size = size;
    }

    pub fn set_file_font(&mut self, name: Option<&str>, size: f64) {
        let appearance = &mut self.workspace.appearance;
        appearance.file_font_name = name.map(str::to_owned);
        appearance.file_font_size = size;
    }

    pub fn set_worktree_defaults(&mut self, defaults: WorktreeSettings) {
        self.workspace.worktree_defaults = defaults;
    }

    pub fn set_notification_preference(&mut self, preference: NotificationPreference) {
        self.workspace.notification_preference = preference;
    }

    pub fn set_preferred_agent(&mut self, id: Option<&str>) {
        self.workspace.preferred_agent_id = id.map(str::to_owned);
    }

    pub fn set_custom_agent_command(&mut self, command: &str) {
        command.clone_into(&mut self.workspace.custom_agent_command);
    }

    /// An empty line removes the entry. Emptiness, not blankness: this is
    /// written per keystroke, and trimming eats the space between two flags.
    pub fn set_agent_flags(&mut self, flags: &str, id: &str) {
        if flags.is_empty() {
            self.workspace.agent_flags.remove(id);
        } else {
            self.workspace
                .agent_flags
                .insert(id.to_owned(), flags.to_owned());
        }
    }

    /// A model or effort is one agent's, so another agent starts at its own defaults.
    pub fn set_rename_agent(&mut self, id: Option<&str>) {
        if self.workspace.rename_agent_id.as_deref() == id {
            return;
        }
        self.workspace.rename_agent_id = id.map(str::to_owned);
        self.workspace.rename_model = None;
        self.workspace.rename_effort = None;
    }

    /// An effort the model does not take is dropped, so none reaches its CLI.
    pub fn set_rename_model(&mut self, model: Option<&str>) {
        self.workspace.rename_model = model.map(str::to_owned);
        let offers_effort = |effort: &str| {
            let one_shot = self
                .workspace
                .rename_agent_id
                .as_deref()
                .and_then(agent)
                .map(|it| &it.one_shot);
            one_shot.is_some_and(|it| it.offers_effort(effort, model))
        };
        if let Some(effort) = self.workspace.rename_effort.as_deref()
            && !offers_effort(effort)
        {
            self.workspace.rename_effort = None;
        }
    }

    pub fn set_rename_effort(&mut self, effort: Option<&str>) {
        self.workspace.rename_effort = effort.map(str::to_owned);
    }

    pub fn set_auto_starts_agent(&mut self, enabled: bool) {
        self.workspace.auto_starts_agent = enabled;
    }

    pub fn set_auto_starts_agent_on_create(&mut self, enabled: bool) {
        self.workspace.auto_starts_agent_on_create = enabled;
    }

    pub fn set_preferred_shell(&mut self, id: Option<&str>) {
        self.workspace.preferred_shell_id = id.map(str::to_owned);
    }

    pub fn set_custom_shell_path(&mut self, path: &str) {
        path.clone_into(&mut self.workspace.custom_shell_path);
    }

    pub fn set_preferred_editor(&mut self, id: Option<&str>) {
        self.workspace.preferred_editor_id = id.map(str::to_owned);
    }

    pub fn set_custom_editor_command(&mut self, command: &str) {
        command.clone_into(&mut self.workspace.custom_editor_command);
    }

    pub fn set_opens_terminal_on_select(&mut self, enabled: bool) {
        self.workspace.opens_terminal_on_select = enabled;
    }

    pub fn set_opens_terminal_on_create(&mut self, enabled: bool) {
        self.workspace.opens_terminal_on_create = enabled;
    }

    pub fn set_confirms_worktree_removal(&mut self, enabled: bool) {
        self.workspace.confirms_worktree_removal = enabled;
    }

    pub fn set_deletes_branch_with_worktree(&mut self, enabled: bool) {
        self.workspace.deletes_branch_with_worktree = enabled;
    }

    pub fn set_trashes_removed_worktrees(&mut self, enabled: bool) {
        self.workspace.trashes_removed_worktrees = enabled;
    }

    pub fn set_sends_conflicts_to_preferred_agent(&mut self, enabled: bool) {
        self.workspace.sends_conflicts_to_preferred_agent = enabled;
    }

    /// Every worktree's block moves with the start, so none is left outside the range.
    pub fn set_port_block_start(&mut self, port: i64) {
        self.workspace.port_block_start = port_block::clamped(port, &port_block::STARTS);
        self.workspace.settle_port_blocks(&BTreeSet::new());
    }

    pub fn set_port_block_size(&mut self, size: i64) {
        self.workspace.port_block_size = port_block::clamped(size, &port_block::SIZES);
        self.workspace.settle_port_blocks(&BTreeSet::new());
    }

    /// Negative reads as no limit, like zero.
    pub fn set_project_hook_timeout_seconds(&mut self, seconds: i64) {
        self.workspace.project_hook_timeout_seconds = seconds.max(0);
    }

    pub fn set_git_status_indicator(&mut self, indicator: GitStatusIndicator) {
        self.workspace.git_status_indicator = indicator;
    }

    pub fn set_diff_algorithm(&mut self, algorithm: DiffAlgorithm) {
        self.workspace.diff_algorithm = algorithm;
    }

    pub fn set_shortcut_overrides(&mut self, overrides: ShortcutOverrides) {
        self.workspace.shortcut_overrides = overrides;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::project::Project;
    use crate::model::workspace::Workspace;
    use crate::store::StateFile;

    fn store() -> WorkspaceStore {
        let workspace = Workspace {
            projects: vec![Project::new(Path::new("/repos/demo"))],
            ..Workspace::default()
        };
        WorkspaceStore::new(
            workspace,
            StateFile::new(PathBuf::from("/nonexistent/multishell-state.json")),
        )
    }

    #[test]
    fn choosing_another_rename_agent_drops_the_model_and_effort_chosen_for_the_last() {
        let mut store = store();
        store.set_rename_agent(Some("claude"));
        store.set_rename_model(Some("opus"));
        store.set_rename_effort(Some("high"));

        store.set_rename_agent(Some("claude"));
        assert_eq!(store.workspace().rename_model.as_deref(), Some("opus"));

        store.set_rename_agent(Some("codex"));
        assert_eq!(store.workspace().rename_model, None);
        assert_eq!(store.workspace().rename_effort, None);
    }

    #[test]
    fn a_rename_model_drops_an_effort_it_does_not_take() {
        let mut store = store();
        store.set_rename_agent(Some("claude"));
        store.set_rename_effort(Some("high"));
        store.set_rename_model(None);
        assert_eq!(store.workspace().rename_effort.as_deref(), Some("high"));

        store.set_rename_effort(Some("no-such-effort"));
        store.set_rename_model(None);
        assert_eq!(store.workspace().rename_effort, None);
    }

    #[test]
    fn empty_agent_flags_remove_the_entry_and_spaces_are_kept() {
        let mut store = store();
        store.set_agent_flags("--verbose ", "claude");
        assert_eq!(store.workspace().agent_flags["claude"], "--verbose ");

        store.set_agent_flags("", "claude");
        assert!(!store.workspace().agent_flags.contains_key("claude"));
    }

    #[test]
    fn port_numbers_are_held_to_the_ports_there_are_and_a_negative_timeout_to_none() {
        let mut store = store();
        store.set_port_block_start(99_999);
        assert_eq!(store.workspace().port_block_start, port_block::HIGHEST_PORT);
        store.set_port_block_size(0);
        assert_eq!(store.workspace().port_block_size, 1);
        store.set_project_hook_timeout_seconds(-5);
        assert_eq!(store.workspace().project_hook_timeout_seconds, 0);
    }

    #[test]
    fn a_projects_settings_are_replaced_whole_and_an_unknown_project_is_left_alone() {
        let mut store = store();
        let mut settings = ProjectSettings::default();
        settings.branch_prefix = Some("kp/".to_owned());
        store.set_project_settings(Path::new("/repos/demo"), settings.clone());
        store.set_project_settings(Path::new("/repos/other"), ProjectSettings::default());
        assert_eq!(store.workspace().projects[0].settings, settings);
    }
}
