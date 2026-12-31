//! The All Projects pages: what every project follows unless it overrides it.

mod agent_settings;
mod appearance;
mod general;
mod notifications;
mod terminal;
mod worktrees;

use gpui::{AnyElement, Context, Window};
use multishell_ui::components::settings_style::colors::SettingsColors;

use super::location::SettingsSection;
use super::window::SettingsView;
use super::{agent_hooks, shortcuts_page};
use crate::workspace_state::saved_workspace;

/// The page's groups for `section`, top to bottom.
pub(super) fn groups(
    view: &mut SettingsView,
    section: SettingsSection,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let Some(workspace) = saved_workspace(cx).cloned() else {
        return Vec::new();
    };
    match section {
        SettingsSection::General => general::groups(view, &workspace, colors, window, cx),
        SettingsSection::WorktreesNew => {
            worktrees::new_worktrees(view, &workspace, colors, window, cx)
        }
        SettingsSection::WorktreesExisting => {
            worktrees::existing_worktrees(view, &workspace, colors, cx)
        }
        SettingsSection::Terminal => terminal::groups(view, &workspace, colors, window, cx),
        SettingsSection::AgentSettings => {
            agent_settings::groups(view, &workspace, colors, window, cx)
        }
        SettingsSection::AgentHooks => agent_hooks::groups(view, colors, window, cx),
        SettingsSection::Notifications => notifications::groups(&workspace, colors, cx),
        SettingsSection::Appearance => appearance::groups(view, &workspace, colors, cx),
        SettingsSection::ShortcutsFile
        | SettingsSection::ShortcutsEdit
        | SettingsSection::ShortcutsView
        | SettingsSection::ShortcutsTerminal => shortcuts_page::groups(view, section, colors, cx),
        _ => Vec::new(),
    }
}
