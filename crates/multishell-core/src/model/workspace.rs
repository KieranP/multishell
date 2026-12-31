//! The whole sidebar, every open tab and every app-wide setting, as the state file holds
//! them. Collections are flat and joined by id; array order is display order.

mod agent_settings;
mod display_names;
mod lookup;
mod port_blocks;
mod repair;
mod retired_agents;

use crate::integrations::editors;
use crate::integrations::shells::{LOGIN_SHELL_ID, effective_shell_path};
use crate::shared::choice::effective_id;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::port_block::{self, DEFAULT_SIZE, DEFAULT_START, SIZES, STARTS};
use super::project::{Project, ProjectId};
use super::session::{OwedClose, TerminalSession};
use super::settings::{
    ChangeScope, DiffAlgorithm, FileTabLayout, FileTabRendering, GitStatusIndicator,
    NotificationPreference, SavedAppearance, ShortcutOverrides, WorktreeSettings,
    WorktreeSortOrder,
};
use super::tabs::{AllChangesTab, FileTab, GroupId, TabGroup, TabId, TerminalTab};
use super::worktree::{Worktree, WorktreeId};
use crate::shared::decoding::{lossy, present_or_default, tolerant};
use crate::shared::files_panel::FilesPanelMode;

const DEFAULT_PROJECT_HOOK_TIMEOUT_SECONDS: i64 = 60;

/// Every key is one state files hold: a renamed field keeps it, as `preferred_shell_id` keeps
/// `defaultShell`. docs/design/state-and-store.md says what an absent or bad field costs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "StoredWorkspace")]
pub struct SavedWorkspace {
    pub projects: Vec<Project>,
    pub worktrees: Vec<Worktree>,
    pub sessions: Vec<TerminalSession>,
    /// Never one of `sessions`, whose shells are wanted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owed_closes: Vec<OwedClose>,
    pub tabs: Vec<TerminalTab>,
    /// Under a key an older build ignores, so it drops them and keeps the
    /// rest; see docs/design/files/file-tabs.md.
    pub file_tabs: Vec<FileTab>,
    pub all_changes_tabs: Vec<AllChangesTab>,
    /// Each worktree's groups left to right; a worktree with tabs has one.
    pub tab_groups: Vec<TabGroup>,
    #[serde(rename = "selectedWorktreeID", skip_serializing_if = "Option::is_none")]
    pub selected_worktree_id: Option<WorktreeId>,
    /// Which group a worktree's keystrokes go to. Here and not on `Worktree`,
    /// whose records git replaces on every refresh, as for the maps below.
    pub focused_group_by_worktree: BTreeMap<WorktreeId, GroupId>,
    #[serde(rename = "worktreeNames")]
    pub custom_worktree_names: BTreeMap<WorktreeId, String>,
    #[serde(rename = "hiddenWorktrees")]
    pub hidden_worktree_ids: BTreeSet<WorktreeId>,
    /// Each worktree's port block, by index from `port_block_start`.
    pub port_blocks: BTreeMap<WorktreeId, i64>,
    pub port_block_start: i64,
    pub port_block_size: i64,

    #[serde(rename = "preferredAgentID", skip_serializing_if = "Option::is_none")]
    pub preferred_agent_id: Option<String>,
    pub custom_agent_command: String,
    pub agent_flags: BTreeMap<String, String>,
    #[serde(rename = "renameAgentID", skip_serializing_if = "Option::is_none")]
    pub rename_agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename_effort: Option<String>,
    #[serde(rename = "autoStartAgent")]
    pub auto_starts_agent: bool,
    #[serde(rename = "autoStartAgentOnCreate")]
    pub auto_starts_agent_on_create: bool,
    #[serde(rename = "defaultShell", skip_serializing_if = "Option::is_none")]
    pub preferred_shell_id: Option<String>,
    pub custom_shell_path: String,
    #[serde(rename = "preferredEditorID", skip_serializing_if = "Option::is_none")]
    pub preferred_editor_id: Option<String>,
    pub custom_editor_command: String,
    pub opens_terminal_on_select: bool,
    pub opens_terminal_on_create: bool,
    pub shows_active_worktrees_first: bool,
    pub confirms_worktree_removal: bool,
    pub deletes_branch_with_worktree: bool,
    pub trashes_removed_worktrees: bool,
    #[serde(rename = "sendConflictsToPreferredAgent")]
    pub sends_conflicts_to_preferred_agent: bool,
    /// Zero is no limit.
    #[serde(rename = "hookTimeoutSeconds")]
    pub project_hook_timeout_seconds: i64,
    pub shows_files_panel: bool,
    pub shows_ignored_files: bool,
    pub shows_all_terminals: bool,

    pub appearance: SavedAppearance,
    pub worktree_defaults: WorktreeSettings,
    #[serde(rename = "notifications")]
    pub notification_preference: NotificationPreference,
    pub worktree_sort_order: WorktreeSortOrder,
    pub git_status_indicator: GitStatusIndicator,
    pub diff_algorithm: DiffAlgorithm,
    pub file_tab_layout: FileTabLayout,
    pub file_tab_rendering: FileTabRendering,
    pub files_panel_mode: FilesPanelMode,
    pub change_scope: ChangeScope,
    #[serde(rename = "shortcuts")]
    pub shortcut_overrides: ShortcutOverrides,
}

impl Default for SavedWorkspace {
    fn default() -> SavedWorkspace {
        SavedWorkspace::from(StoredWorkspace::default())
    }
}

impl SavedWorkspace {
    pub fn project_ids(&self) -> HashSet<ProjectId> {
        self.projects.iter().map(|it| it.id().clone()).collect()
    }

    pub fn worktree_ids(&self) -> HashSet<WorktreeId> {
        self.worktrees.iter().map(|it| it.id().clone()).collect()
    }

    /// `project_hook_timeout_seconds` as the runner takes it; `None` for no limit.
    pub fn project_hook_timeout(&self) -> Option<Duration> {
        u64::try_from(self.project_hook_timeout_seconds)
            .ok()
            .filter(|seconds| *seconds > 0)
            .map(Duration::from_secs)
    }

    /// The editor All Projects names, `None` for none.
    pub fn global_editor_id(&self) -> Option<&str> {
        effective_id(self.preferred_editor_id.as_deref(), None, editors::NONE_ID)
    }

    /// The shell All Projects names, `None` for the login shell.
    pub fn global_shell_id(&self) -> Option<&str> {
        effective_id(self.preferred_shell_id.as_deref(), None, LOGIN_SHELL_ID)
    }

    /// `global_shell_id` where `project` follows it: on another host it does
    /// not, as the global names a file on this machine.
    pub fn global_shell_id_for(&self, project: &Project) -> Option<&str> {
        self.global_shell_id().filter(|_| project.host.is_none())
    }

    /// The shell a project's panes start, `None` for its host's login shell.
    pub fn shell_path_for(&self, project: &Project) -> Option<String> {
        effective_shell_path(
            self.global_shell_id_for(project),
            project.settings.preferred_shell_id.as_deref(),
            &self.custom_shell_path,
        )
    }
}

/// The file's shape with each field's decode verb. The defaults some fields
/// take from others, and the legacy keys, are settled in `From`.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredWorkspace {
    #[serde(default, deserialize_with = "present_or_default")]
    projects: Vec<Project>,
    #[serde(default, deserialize_with = "lossy")]
    worktrees: Vec<Worktree>,
    #[serde(default, deserialize_with = "lossy")]
    sessions: Vec<TerminalSession>,
    #[serde(default, deserialize_with = "lossy")]
    owed_closes: Vec<OwedClose>,
    #[serde(default, deserialize_with = "lossy")]
    tabs: Vec<TerminalTab>,
    #[serde(default, deserialize_with = "lossy")]
    file_tabs: Vec<FileTab>,
    #[serde(default, deserialize_with = "lossy")]
    all_changes_tabs: Vec<AllChangesTab>,
    #[serde(default, deserialize_with = "lossy")]
    tab_groups: Vec<TabGroup>,
    #[serde(rename = "selectedWorktreeID", default)]
    selected_worktree_id: Option<WorktreeId>,
    #[serde(default, deserialize_with = "present_or_default")]
    focused_group_by_worktree: BTreeMap<WorktreeId, GroupId>,
    #[serde(
        rename = "worktreeNames",
        default,
        deserialize_with = "present_or_default"
    )]
    custom_worktree_names: BTreeMap<WorktreeId, String>,
    /// Tolerated: a malformed list costs which rows were hidden, not the file.
    #[serde(rename = "hiddenWorktrees", default, deserialize_with = "tolerant")]
    hidden_worktree_ids: BTreeSet<WorktreeId>,
    /// Each entry alone: a block is given again on load, so a bad one costs itself.
    #[serde(default, deserialize_with = "tolerant")]
    port_blocks: BTreeMap<WorktreeId, Value>,
    #[serde(default, deserialize_with = "tolerant")]
    port_block_start: Option<i64>,
    #[serde(default, deserialize_with = "tolerant")]
    port_block_size: Option<i64>,

    #[serde(rename = "preferredAgentID", default)]
    preferred_agent_id: Option<String>,
    #[serde(default, deserialize_with = "present_or_default")]
    custom_agent_command: String,
    #[serde(default, deserialize_with = "present_or_default")]
    agent_flags: BTreeMap<String, String>,
    #[serde(rename = "renameAgentID", default)]
    rename_agent_id: Option<String>,
    #[serde(default)]
    rename_model: Option<String>,
    #[serde(default)]
    rename_effort: Option<String>,
    #[serde(
        rename = "autoStartAgent",
        default,
        deserialize_with = "present_or_default"
    )]
    auto_starts_agent: bool,
    #[serde(rename = "autoStartAgentOnCreate", default)]
    auto_starts_agent_on_create: Option<bool>,
    #[serde(rename = "defaultShell", default)]
    preferred_shell_id: Option<String>,
    #[serde(default, deserialize_with = "present_or_default")]
    custom_shell_path: String,
    #[serde(rename = "preferredEditorID", default)]
    preferred_editor_id: Option<String>,
    #[serde(default, deserialize_with = "present_or_default")]
    custom_editor_command: String,
    #[serde(default)]
    opens_terminal_on_select: Option<bool>,
    #[serde(default)]
    opens_terminal_on_create: Option<bool>,
    #[serde(default, deserialize_with = "present_or_default")]
    shows_active_worktrees_first: bool,
    #[serde(default)]
    confirms_worktree_removal: Option<bool>,
    #[serde(default, deserialize_with = "present_or_default")]
    deletes_branch_with_worktree: bool,
    #[serde(default)]
    trashes_removed_worktrees: Option<bool>,
    #[serde(
        rename = "sendConflictsToPreferredAgent",
        default,
        deserialize_with = "present_or_default"
    )]
    sends_conflicts_to_preferred_agent: bool,
    #[serde(rename = "hookTimeoutSeconds", default)]
    project_hook_timeout_seconds: Option<i64>,
    #[serde(default, deserialize_with = "present_or_default")]
    shows_files_panel: bool,
    #[serde(default)]
    shows_ignored_files: Option<bool>,
    #[serde(default, deserialize_with = "present_or_default")]
    shows_all_terminals: bool,

    #[serde(default, deserialize_with = "present_or_default")]
    appearance: SavedAppearance,
    #[serde(default, deserialize_with = "present_or_default")]
    worktree_defaults: WorktreeSettings,
    #[serde(rename = "notifications", default, deserialize_with = "tolerant")]
    notification_preference: NotificationPreference,
    #[serde(default, deserialize_with = "tolerant")]
    worktree_sort_order: WorktreeSortOrder,
    #[serde(default, deserialize_with = "tolerant")]
    git_status_indicator: GitStatusIndicator,
    #[serde(default, deserialize_with = "tolerant")]
    diff_algorithm: DiffAlgorithm,
    #[serde(default, deserialize_with = "tolerant")]
    file_tab_layout: FileTabLayout,
    #[serde(default, deserialize_with = "tolerant")]
    file_tab_rendering: FileTabRendering,
    #[serde(default, deserialize_with = "tolerant")]
    files_panel_mode: FilesPanelMode,
    #[serde(default, deserialize_with = "tolerant")]
    change_scope: ChangeScope,
    #[serde(rename = "shortcuts", default, deserialize_with = "tolerant")]
    shortcut_overrides: ShortcutOverrides,

    /// A file written before groups names no group but says which tab each
    /// worktree showed. Read here, or the group made for them shows its first.
    #[serde(default, deserialize_with = "tolerant")]
    active_tab_by_worktree: BTreeMap<WorktreeId, TabId>,
}

impl From<StoredWorkspace> for SavedWorkspace {
    fn from(stored: StoredWorkspace) -> SavedWorkspace {
        let opens_terminal_on_select = stored.opens_terminal_on_select.unwrap_or(true);
        let mut workspace = SavedWorkspace {
            projects: stored.projects,
            worktrees: stored.worktrees,
            sessions: stored.sessions,
            owed_closes: stored.owed_closes,
            tabs: stored.tabs,
            file_tabs: stored.file_tabs,
            all_changes_tabs: stored.all_changes_tabs,
            tab_groups: stored.tab_groups,
            selected_worktree_id: stored.selected_worktree_id,
            focused_group_by_worktree: stored.focused_group_by_worktree,
            custom_worktree_names: stored.custom_worktree_names,
            hidden_worktree_ids: stored.hidden_worktree_ids,
            port_blocks: stored
                .port_blocks
                .into_iter()
                .filter_map(|(id, value)| Some((id, value.as_i64()?)))
                .collect(),
            port_block_start: port_block::clamped(
                stored.port_block_start.unwrap_or(DEFAULT_START),
                &STARTS,
            ),
            port_block_size: port_block::clamped(
                stored.port_block_size.unwrap_or(DEFAULT_SIZE),
                &SIZES,
            ),
            preferred_agent_id: stored.preferred_agent_id,
            custom_agent_command: stored.custom_agent_command,
            agent_flags: stored.agent_flags,
            rename_agent_id: stored.rename_agent_id,
            rename_model: stored.rename_model,
            rename_effort: stored.rename_effort,
            auto_starts_agent: stored.auto_starts_agent,
            // State from before the two were split says one thing about both.
            auto_starts_agent_on_create: stored
                .auto_starts_agent_on_create
                .unwrap_or(stored.auto_starts_agent),
            preferred_shell_id: stored.preferred_shell_id,
            custom_shell_path: stored.custom_shell_path,
            preferred_editor_id: stored.preferred_editor_id,
            custom_editor_command: stored.custom_editor_command,
            opens_terminal_on_select,
            // A create opened its terminal through the selection that followed it.
            opens_terminal_on_create: stored
                .opens_terminal_on_create
                .unwrap_or(opens_terminal_on_select),
            shows_active_worktrees_first: stored.shows_active_worktrees_first,
            confirms_worktree_removal: stored.confirms_worktree_removal.unwrap_or(true),
            deletes_branch_with_worktree: stored.deletes_branch_with_worktree,
            trashes_removed_worktrees: stored.trashes_removed_worktrees.unwrap_or(true),
            sends_conflicts_to_preferred_agent: stored.sends_conflicts_to_preferred_agent,
            project_hook_timeout_seconds: stored
                .project_hook_timeout_seconds
                .unwrap_or(DEFAULT_PROJECT_HOOK_TIMEOUT_SECONDS),
            shows_files_panel: stored.shows_files_panel,
            shows_ignored_files: stored.shows_ignored_files.unwrap_or(true),
            shows_all_terminals: stored.shows_all_terminals,
            appearance: stored.appearance,
            worktree_defaults: stored.worktree_defaults,
            notification_preference: stored.notification_preference,
            worktree_sort_order: stored.worktree_sort_order,
            git_status_indicator: stored.git_status_indicator,
            diff_algorithm: stored.diff_algorithm,
            file_tab_layout: stored.file_tab_layout,
            file_tab_rendering: stored.file_tab_rendering,
            files_panel_mode: stored.files_panel_mode,
            change_scope: stored.change_scope,
            shortcut_overrides: stored.shortcut_overrides,
        };
        workspace.adopt_ungrouped_tabs(&stored.active_tab_by_worktree);
        workspace
    }
}

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
mod tests;
