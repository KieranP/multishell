//! Each menu command's words and keys.

use gpui::App;
use multishell_core::model::settings::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutOverrides,
};
use multishell_ui::theme::Theme;

use crate::project_actions::OfferedAction;
use crate::settings::shortcuts::command_title;
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// A theme as the Theme menu lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListedTheme {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
}

impl ListedTheme {
    pub(super) fn of(theme: &'static Theme) -> ListedTheme {
        ListedTheme {
            id: theme.id(),
            name: theme.name(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MenuCommand {
    About,
    BringAllToFront,
    /// One Settings > Shortcuts lists, so its words are that page's.
    Shortcut(ShortcutCommand),
    ChooseTheme(ListedTheme),
    DebugTools,
    FullScreen,
    HiddenFiles,
    HideApp,
    HideOtherApps,
    Minimize,
    Quit,
    /// One of the selected worktree's project's, by its name.
    RunAction(OfferedAction),
    Settings,
    ShowAllApps,
    Zoom,
}

impl MenuCommand {
    pub(super) fn title(&self) -> String {
        use MenuCommand::*;
        match self {
            About => t!("menu-about"),
            BringAllToFront => t!("menu-bring-all-to-front"),
            Shortcut(command) => command_title(*command),
            ChooseTheme(theme) => theme.name.to_owned(),
            DebugTools => t!("menu-enable-debug-tools"),
            FullScreen => t!("menu-full-screen"),
            HiddenFiles => t!("menu-show-hidden-files"),
            HideApp => t!("menu-hide"),
            HideOtherApps => t!("menu-hide-others"),
            Minimize => t!("menu-minimize"),
            Quit => t!("menu-quit"),
            RunAction(action) => action.name.clone(),
            Settings => t!("menu-settings"),
            ShowAllApps => t!("menu-show-all"),
            Zoom => t!("menu-zoom"),
        }
    }

    /// With the user's changes; an item Settings does not list has keys no
    /// command may take, and on Linux has some only where `ReservedShortcut` does.
    pub(super) fn keys(&self, shortcuts: &ShortcutOverrides) -> Option<KeyCombination> {
        use MenuCommand::*;
        let reserved = match self {
            Shortcut(command) => return shortcuts.keys(*command),
            RunAction(action) => return action.keys,
            FullScreen => ReservedShortcut::FullScreen,
            HideApp => ReservedShortcut::Hide,
            HideOtherApps => ReservedShortcut::HideOthers,
            Minimize => ReservedShortcut::Minimize,
            Quit => ReservedShortcut::Quit,
            Settings => ReservedShortcut::Settings,
            About | BringAllToFront | ChooseTheme(_) | DebugTools | HiddenFiles | ShowAllApps
            | Zoom => return None,
        };
        reserved.combination(shortcuts.platform())
    }

    /// The Edit menu's own six, which act on whatever holds the keyboard.
    pub(super) fn is_for_keyboard_holder(&self) -> bool {
        use ShortcutCommand::{Redo, Undo};
        matches!(self, MenuCommand::Shortcut(command)
            if command.pane_keeps_binding() || matches!(command, Undo | Redo))
    }
}

/// The keys every command has now, the user's changes among them.
pub(crate) fn shortcuts_in_force(cx: &App) -> ShortcutOverrides {
    saved_workspace(cx)
        .map(|it| it.shortcut_overrides.clone())
        .unwrap_or_default()
}

/// As a tooltip ends, ` (⌘D)`; blank for a command with no keys.
pub(crate) fn keys_in_parentheses(
    command: ShortcutCommand,
    shortcuts: &ShortcutOverrides,
) -> String {
    shortcuts
        .keys(command)
        .map(|keys| {
            t!(
                "shortcuts-in-parentheses",
                keys = keys.label(shortcuts.platform())
            )
        })
        .unwrap_or_default()
}
