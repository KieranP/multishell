//! Each menu command's words and keys.

use gpui::{Action, App, OsAction};
use multishell_core::model::settings::{
    KeyCombination, ReservedShortcut, ShortcutCommand, ShortcutOverrides,
};
use multishell_ui::components::text_field;
use multishell_ui::theme::Theme;

use crate::project_actions::OfferedAction;
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// The menu item's title, which the page lists the command by.
pub(crate) fn command_title(command: ShortcutCommand) -> String {
    use ShortcutCommand::*;
    match command {
        NewTab => t!("menu-new-tab"),
        NewShellTab => t!("menu-new-shell-tab"),
        NewAgentTab => t!("menu-new-agent-tab"),
        NewWorktree => t!("menu-new-worktree"),
        NewProject => t!("menu-new-project"),
        OpenInEditor => t!("action-open-in-editor"),
        ClosePane => t!("menu-close-pane"),
        CloseTab => t!("menu-close-tab"),
        Undo => t!("menu-undo"),
        Redo => t!("menu-redo"),
        Cut => t!("menu-cut"),
        Copy => t!("action-copy"),
        Paste => t!("menu-paste"),
        SelectAll => t!("menu-select-all"),
        Find => t!("menu-find-item"),
        FindNext => t!("menu-find-next"),
        FindPrevious => t!("menu-find-previous"),
        CloseFind => t!("menu-close-find"),
        ToggleAgentBoard => t!("label-agents-dashboard"),
        QuickSwitcher => t!("menu-quick-switcher"),
        QuickSwitcherCommands => t!("menu-quick-switcher-commands"),
        FilesPane => t!("menu-files-pane"),
        FilterProjects => t!("menu-filter-projects"),
        ChangesPane => t!("menu-changes-pane"),
        ReviewPane => t!("menu-review-pane"),
        SearchPane => t!("menu-search-pane"),
        SplitRight => t!("menu-split-right"),
        SplitDown => t!("menu-split-down"),
        FocusNextPane => t!("menu-focus-next-pane"),
        FocusPreviousPane => t!("menu-focus-previous-pane"),
        MoveTabToNewGroup => t!("menu-move-tab-to-new-group"),
        FocusNextGroup => t!("menu-focus-next-group"),
        FocusPreviousGroup => t!("menu-focus-previous-group"),
        NextTab => t!("menu-next-tab"),
        PreviousTab => t!("menu-previous-tab"),
    }
}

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
    ArrangeInFront,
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
    MinimizeAll,
    Quit,
    /// One of the selected worktree's project's, by its name.
    RunAction(OfferedAction),
    Settings,
    ShowAllApps,
    Zoom,
    ZoomAll,
}

/// On a Mac each takes the place of the item above it while ⌥ is held.
#[cfg(target_os = "macos")]
pub(super) const SHOWN_WITH_OPTION: [MenuCommand; 3] = [
    MenuCommand::MinimizeAll,
    MenuCommand::ZoomAll,
    MenuCommand::ArrangeInFront,
];

impl MenuCommand {
    pub(super) fn title(&self) -> String {
        use MenuCommand::*;
        match self {
            About => t!("menu-about"),
            ArrangeInFront => t!("menu-arrange-in-front"),
            BringAllToFront => t!("menu-bring-all-to-front"),
            Shortcut(command) => command_title(*command),
            ChooseTheme(theme) => theme.name.to_owned(),
            DebugTools => t!("menu-enable-debug-tools"),
            FullScreen => t!("menu-full-screen"),
            HiddenFiles => t!("menu-show-hidden-files"),
            HideApp => t!("menu-hide"),
            HideOtherApps => t!("menu-hide-others"),
            Minimize => t!("menu-minimize"),
            MinimizeAll => t!("menu-minimize-all"),
            Quit => t!("menu-quit"),
            RunAction(action) => action.name.clone(),
            Settings => t!("menu-settings"),
            ShowAllApps => t!("menu-show-all"),
            Zoom => t!("menu-zoom"),
            ZoomAll => t!("menu-zoom-all"),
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
            MinimizeAll => ReservedShortcut::MinimizeAll,
            Quit => ReservedShortcut::Quit,
            Settings => ReservedShortcut::Settings,
            About | ArrangeInFront | BringAllToFront | ChooseTheme(_) | DebugTools
            | HiddenFiles | ShowAllApps | Zoom | ZoomAll => return None,
        };
        reserved.combination(shortcuts.platform())
    }

    /// The Edit menu's own six, which act on whatever holds the keyboard.
    pub(super) fn is_for_keyboard_holder(&self) -> bool {
        self.edit_actions().is_some()
    }

    /// What an Edit item sends whatever holds the keyboard, and the action macOS knows it by.
    pub(super) fn edit_actions(&self) -> Option<(Box<dyn Action>, OsAction)> {
        let MenuCommand::Shortcut(command) = self else {
            return None;
        };
        Some(match command {
            ShortcutCommand::Copy => (Box::new(text_field::Copy), OsAction::Copy),
            ShortcutCommand::Cut => (Box::new(text_field::Cut), OsAction::Cut),
            ShortcutCommand::Paste => (Box::new(text_field::Paste), OsAction::Paste),
            ShortcutCommand::Redo => (Box::new(text_field::Redo), OsAction::Redo),
            ShortcutCommand::SelectAll => (Box::new(text_field::SelectAll), OsAction::SelectAll),
            ShortcutCommand::Undo => (Box::new(text_field::Undo), OsAction::Undo),
            _ => return None,
        })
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
