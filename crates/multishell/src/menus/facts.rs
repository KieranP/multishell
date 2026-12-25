//! What each menu item's greying and tick are worked out from.

use gpui::{App, Window};
use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides};
use multishell_ui::appearance::Appearance;
use multishell_ui::clipboard::has_nothing_to_paste;

use super::command::{ListedTheme, MenuCommand, shortcuts_in_force};
use crate::debug_tools::are_debug_tools_on;
use crate::files_panel::{PanelPage, saved_page};
use crate::project_actions::{OfferedAction, actions_of, can_run_actions_in};
use crate::themes::every_theme;
use crate::workspace::{Workspace, worktree_in_view};
use crate::workspace_state::saved_workspace;

/// The default is the window not open yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MenuFacts {
    /// The selected worktree's in force, as the play menu groups them.
    pub(crate) actions: Vec<Vec<OfferedAction>>,
    pub(crate) are_debug_tools_on: bool,
    pub(crate) can_run_actions: bool,
    pub(crate) has_nothing_to_paste: bool,
    pub(crate) has_project: bool,
    pub(crate) has_worktree_in_view: bool,
    /// A sheet holds the window, so nothing under it acts.
    pub(crate) is_sheet_up: bool,
    /// Whose keys the items draw, and whose menus these are.
    pub(crate) shortcuts: ShortcutOverrides,
    pub(crate) shows_hidden_files: bool,
    pub(crate) shown_page: Option<PanelPage>,
    pub(crate) tab: Option<TabInView>,
    /// The id of the one drawn in.
    pub(crate) theme: Option<&'static str>,
    /// The user's among them.
    pub(crate) themes: Vec<ListedTheme>,
}

/// The focused group's shown tab, and what stands beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TabInView {
    pub(crate) is_terminal: bool,
    pub(crate) is_split: bool,
    pub(crate) has_neighbour: bool,
    pub(crate) has_other_group: bool,
    /// Whether Find has something to search, and whether its bar is up.
    pub(crate) find: Option<FindInView>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FindInView {
    pub(crate) is_bar_up: bool,
}

impl MenuFacts {
    pub(super) fn without_window(cx: &App) -> MenuFacts {
        MenuFacts {
            are_debug_tools_on: are_debug_tools_on(cx),
            has_nothing_to_paste: has_nothing_to_paste(cx),
            shortcuts: shortcuts_in_force(cx),
            ..MenuFacts::default()
        }
    }

    pub(crate) fn of(workspace: &Workspace, window: &Window, cx: &App) -> MenuFacts {
        let saved = saved_workspace(cx);
        let selected = saved.and_then(|it| it.selected_worktree_id.as_ref());
        MenuFacts {
            actions: selected
                .map(|worktree| actions_of(worktree, cx).in_force)
                .unwrap_or_default(),
            are_debug_tools_on: are_debug_tools_on(cx),
            can_run_actions: selected.is_some_and(|it| can_run_actions_in(it, cx)),
            has_nothing_to_paste: has_nothing_to_paste(cx),
            has_project: saved.is_some_and(|it| !it.projects.is_empty()),
            has_worktree_in_view: worktree_in_view(cx).is_some(),
            is_sheet_up: workspace.is_sheet_up(),
            shortcuts: shortcuts_in_force(cx),
            shows_hidden_files: saved.is_some_and(|it| it.shows_ignored_files),
            shown_page: saved
                .filter(|it| it.shows_files_panel)
                .map(|_| saved_page(cx)),
            tab: workspace
                .tab_area_in_view(cx)
                .and_then(|area| area.read(cx).tab_in_view(window, cx)),
            theme: cx.try_global::<Appearance>().map(|it| it.theme.id()),
            themes: every_theme(cx).into_iter().map(ListedTheme::of).collect(),
        }
    }
}

pub(super) fn can_act(command: &MenuCommand, facts: &MenuFacts) -> bool {
    use ShortcutCommand::*;
    let shortcut = match command {
        MenuCommand::Shortcut(shortcut) => shortcut,
        MenuCommand::RunAction(_) => return facts.can_run_actions && !facts.is_sheet_up,
        _ => return true,
    };
    if *shortcut == Paste {
        return !facts.has_nothing_to_paste;
    }
    if command.is_for_keyboard_holder() {
        return true;
    }
    if facts.is_sheet_up {
        return false;
    }
    let tab = facts.tab.unwrap_or_default();
    match shortcut {
        Copy | Cut | Paste | Redo | SelectAll | Undo => true,
        FilterProjects | NewProject | QuickSwitcher | QuickSwitcherCommands | ToggleAgentBoard => {
            true
        }
        NewWorktree => facts.has_project,
        NewAgentTab | NewShellTab | NewTab | OpenInEditor => facts.has_worktree_in_view,
        ChangesPane | FilesPane | ReviewPane | SearchPane => {
            facts.shown_page.is_some() || facts.has_worktree_in_view
        }
        ClosePane | CloseTab => facts.tab.is_some(),
        SplitDown | SplitRight => tab.is_terminal,
        FocusNextPane | FocusPreviousPane => tab.is_split,
        NextTab | PreviousTab | MoveTabToNewGroup => tab.has_neighbour,
        FocusNextGroup | FocusPreviousGroup => tab.has_other_group,
        Find => tab.find.is_some(),
        FindNext | FindPrevious | CloseFind => tab.find.is_some_and(|find| find.is_bar_up),
    }
}

pub(super) fn is_checked(command: &MenuCommand, facts: &MenuFacts) -> bool {
    let page = match command {
        MenuCommand::ChooseTheme(theme) => return facts.theme == Some(theme.id),
        MenuCommand::DebugTools => return facts.are_debug_tools_on,
        MenuCommand::HiddenFiles => return facts.shows_hidden_files,
        MenuCommand::Shortcut(ShortcutCommand::FilesPane) => PanelPage::Files,
        MenuCommand::Shortcut(ShortcutCommand::ChangesPane) => PanelPage::Changes,
        MenuCommand::Shortcut(ShortcutCommand::SearchPane) => PanelPage::Search,
        MenuCommand::Shortcut(ShortcutCommand::ReviewPane) => PanelPage::Review,
        _ => return false,
    };
    facts.shown_page == Some(page)
}
