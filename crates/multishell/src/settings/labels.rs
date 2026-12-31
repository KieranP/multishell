//! What the sidebar names each page and part by, and the tile behind its glyph.

use gpui::{Hsla, Rgba};
use multishell_ui::icons::Icon;

use super::location::{SettingsPage, SettingsSection};
use crate::words::t;

pub(super) fn page_title(page: SettingsPage) -> String {
    match page {
        SettingsPage::Actions => t!("settings-actions"),
        SettingsPage::Agents => t!("label-agents"),
        SettingsPage::Appearance => t!("settings-appearance"),
        SettingsPage::General => t!("settings-general"),
        SettingsPage::Hooks => t!("settings-hooks"),
        SettingsPage::Integrations => t!("settings-integrations"),
        SettingsPage::Notifications => t!("settings-notifications"),
        SettingsPage::Shortcuts => t!("settings-shortcuts"),
        SettingsPage::Terminal => t!("settings-terminal"),
        SettingsPage::Worktrees => t!("settings-worktrees"),
    }
}

/// The sidebar row of a part of a split page; `None` for a whole page.
pub(super) fn part_title(section: SettingsSection) -> Option<String> {
    use SettingsSection as S;
    Some(match section {
        S::AgentHooks => t!("settings-agent-hooks"),
        S::AgentSettings => t!("settings-agent-settings"),
        S::HooksCreate => t!("hooks-create"),
        S::HooksDelete => t!("hooks-delete"),
        S::HooksEnvironment => t!("hooks-environment"),
        S::ShortcutsEdit => t!("settings-shortcuts-edit"),
        S::ShortcutsFile => t!("settings-shortcuts-file"),
        S::ShortcutsTerminal => t!("settings-shortcuts-terminal"),
        S::ShortcutsView => t!("settings-shortcuts-view"),
        S::WorktreesExisting => t!("settings-worktrees-existing"),
        S::WorktreesNew => t!("settings-worktrees-new"),
        S::Actions
        | S::Agents
        | S::Appearance
        | S::General
        | S::Integrations
        | S::Notifications
        | S::Terminal
        | S::Worktrees => return None,
    })
}

/// The window's title: the page, and the part where the page is split.
pub(super) fn section_title(section: SettingsSection) -> String {
    let page = page_title(section.page());
    match part_title(section) {
        Some(part) => t!("settings-part-title", page = page, part = part),
        None => page,
    }
}

/// Each page its own colour, as System Settings colours its panes.
pub(super) fn tile_color(page: SettingsPage) -> Hsla {
    let (r, g, b) = match page {
        SettingsPage::Actions => (0.204, 0.659, 0.325),
        SettingsPage::Agents => (0.545, 0.361, 0.965),
        SettingsPage::Appearance => (0.039, 0.518, 1.0),
        SettingsPage::General => (0.557, 0.557, 0.576),
        SettingsPage::Hooks => (0.878, 0.659, 0.0),
        SettingsPage::Integrations => (0.078, 0.639, 0.639),
        SettingsPage::Notifications => (1.0, 0.231, 0.188),
        SettingsPage::Shortcuts => (0.204, 0.78, 0.349),
        SettingsPage::Terminal => (0.227, 0.227, 0.235),
        SettingsPage::Worktrees => (0.941, 0.541, 0.141),
    };
    Hsla::from(Rgba { r, g, b, a: 1.0 })
}

pub(super) fn glyph(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::Actions => Icon::SettingsActions,
        SettingsPage::Agents => Icon::SettingsAgents,
        SettingsPage::Appearance => Icon::SettingsAppearance,
        SettingsPage::General => Icon::SettingsGeneral,
        SettingsPage::Hooks => Icon::SettingsHooks,
        SettingsPage::Integrations => Icon::SettingsIntegrations,
        SettingsPage::Notifications => Icon::SettingsNotifications,
        SettingsPage::Shortcuts => Icon::SettingsShortcuts,
        SettingsPage::Terminal => Icon::SettingsTerminal,
        SettingsPage::Worktrees => Icon::SettingsWorktrees,
    }
}
