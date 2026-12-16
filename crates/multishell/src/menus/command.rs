//! Each menu command's words and keys.

use gpui::OperatingSystem;
use multishell_core::model::settings::ShortcutCommand;

use crate::app::{shortcut_label, window_keys};
use crate::settings::shortcuts::{command_title, keystroke_text};
use crate::theme::Theme;
use crate::words::t;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuCommand {
    /// One Settings > Shortcuts lists, so its words and Mac keys are Core's.
    Shortcut(ShortcutCommand),
    ChooseTheme(ListedTheme),
    FullScreen,
    HiddenFiles,
    HideApp,
    HideOtherApps,
    Minimize,
    Quit,
    Settings,
    ShowAllApps,
    Zoom,
}

impl MenuCommand {
    pub(super) fn title(self) -> String {
        use MenuCommand::*;
        match self {
            Shortcut(command) => command_title(command),
            ChooseTheme(theme) => theme.name.to_owned(),
            FullScreen => t!("menu-full-screen"),
            HiddenFiles => t!("menu-show-hidden-files"),
            HideApp => t!("menu-hide"),
            HideOtherApps => t!("menu-hide-others"),
            Minimize => t!("menu-minimize"),
            Quit => t!("menu-quit"),
            Settings => t!("menu-settings"),
            ShowAllApps => t!("menu-show-all"),
            Zoom => t!("menu-zoom"),
        }
    }

    /// The keys as GPUI spells them.
    pub(super) fn keys(self, os: OperatingSystem) -> Option<String> {
        use MenuCommand::*;
        let is_mac = os == OperatingSystem::Mac;
        let keys = match self {
            Shortcut(command) => return command_keys(command, os),
            FullScreen => window_keys(os, "ctrl-cmd-f", "f11"),
            HideApp if is_mac => "cmd-h",
            HideOtherApps if is_mac => "alt-cmd-h",
            Minimize if is_mac => "cmd-m",
            Quit => window_keys(os, "cmd-q", "ctrl-shift-q"),
            Settings => window_keys(os, "cmd-,", "ctrl-,"),
            ChooseTheme(_) | HiddenFiles | HideApp | HideOtherApps | Minimize | ShowAllApps
            | Zoom => return None,
        };
        Some(keys.to_owned())
    }

    /// The Edit menu's own six, which act on whatever holds the keyboard.
    pub(super) fn is_for_keyboard_holder(self) -> bool {
        use ShortcutCommand::{Redo, Undo};
        matches!(self, MenuCommand::Shortcut(command)
            if command.surface_keeps_binding() || matches!(command, Undo | Redo))
    }
}

pub(crate) fn command_keys(command: ShortcutCommand, os: OperatingSystem) -> Option<String> {
    if os == OperatingSystem::Mac {
        return Some(keystroke_text(command.default_combination()));
    }
    linux_keys(command).map(str::to_owned)
}

/// As a menu or a tooltip names the command's keys, blank where it has none.
pub(crate) fn command_keys_label(command: ShortcutCommand, os: OperatingSystem) -> String {
    command_keys(command, os)
        .map(|keys| shortcut_label(&keys, os))
        .unwrap_or_default()
}

/// Ctrl and a letter belongs to readline and the tty, so each adds Shift, as
/// Ghostty's do, or Alt where Shift is spent; Docs/design/shortcuts.md.
fn linux_keys(command: ShortcutCommand) -> Option<&'static str> {
    use ShortcutCommand::*;
    Some(match command {
        ChangesPane => "ctrl-alt-c",
        ClosePane => "ctrl-shift-w",
        CloseTab => "ctrl-alt-w",
        FilesPane => "ctrl-alt-f",
        FilterProjects => "ctrl-alt-p",
        Find => "ctrl-shift-f",
        FindNext => "ctrl-shift-g",
        FindPrevious => "ctrl-shift-h",
        FocusNextGroup => "ctrl-alt-right",
        FocusNextPane => "ctrl-super-]",
        FocusPreviousGroup => "ctrl-alt-left",
        FocusPreviousPane => "ctrl-super-[",
        MoveTabToNewGroup => "ctrl-alt-g",
        NewAgentTab => "ctrl-super-t",
        NewProject => "ctrl-shift-o",
        NewShellTab => "ctrl-alt-shift-t",
        NewTab => "ctrl-shift-t",
        NewWorktree => "ctrl-shift-n",
        NextTab => "ctrl-tab",
        OpenInEditor => "ctrl-alt-o",
        PreviousTab => "ctrl-shift-tab",
        QuickSwitcher => "ctrl-shift-p",
        QuickSwitcherCommands => "ctrl-alt-shift-p",
        // Bound in a text field alone, so a pane's program keeps Ctrl+Z.
        Redo => "ctrl-shift-z",
        SearchPane => "ctrl-alt-s",
        SplitDown => "ctrl-alt-d",
        SplitRight => "ctrl-shift-d",
        ToggleAgentBoard => "ctrl-alt-a",
        Undo => "ctrl-z",
        CloseFind | Copy | Cut | Paste | ReviewPane | SelectAll => return None,
    })
}
