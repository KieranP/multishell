//! Runs a menu command in the main window, whichever window has the keyboard.

use gpui::{AnyWindowHandle, App, Window};
use multishell_core::model::settings::ShortcutCommand;
use multishell_ui::clipboard;

use super::about;
use super::command::MenuCommand;
use super::facts::{MenuFacts, panel_page_of};
use super::table::{ListedMenuItem, listed_items};
use crate::debug_tools::{are_debug_tools_on, set_debug_tools_on};
use crate::editor_launch::open_worktree_in_editor;
use crate::files_panel::toggle_pane;
use crate::project_actions::run_action;
use crate::quitting::request_quit;
use crate::tabs::TabPosition;
use crate::themes::{apply_theme, theme_or_default};
use crate::workspace::{open_workspace, with_open_workspace, workspace_window, worktree_in_view};
use crate::workspace_state::{change, selected_worktree_id};
use crate::{agents, settings};

/// Not from inside an update of the main window, which it reads.
pub(crate) fn menu_items_now(cx: &mut App) -> Vec<ListedMenuItem> {
    clipboard::look(cx);
    let mut items = listed_items(&facts_now(cx));
    in_front_window(cx, |window, cx| {
        for item in &mut items {
            if let Some((action, _)) = item.command.edit_actions() {
                item.can_act &= window.is_action_available(action.as_ref(), cx);
            }
        }
    });
    items
}

fn facts_now(cx: &mut App) -> MenuFacts {
    with_open_workspace(cx, |workspace, window, cx| {
        MenuFacts::of(workspace, window, cx)
    })
    .unwrap_or_else(|| MenuFacts::without_window(cx))
}

/// The user's own. The close keys go to the window with the keyboard, which on macOS may be one
/// GPUI does not know, such as the About panel.
pub(crate) fn perform(command: MenuCommand, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if is_close(&command)
        && (multishell_platform::close_key_panel() || cx.active_window().is_none())
    {
        return;
    }
    perform_in_main_window(command, cx);
}

/// Does nothing where the item is greyed, as its keys are not.
fn perform_in_main_window(command: MenuCommand, cx: &mut App) {
    if is_close(&command) && settings::is_in_front(cx) {
        return settings::close(cx);
    }
    if !super::facts::can_act(&command, &facts_now(cx)) {
        return;
    }
    if let Some((action, _)) = command.edit_actions() {
        return in_front_window(cx, |window, cx| window.dispatch_action(action, cx));
    }
    match command {
        MenuCommand::About => in_front_window(cx, about::show),
        MenuCommand::ArrangeInFront => {
            #[cfg(target_os = "macos")]
            multishell_platform::arrange_in_front();
        }
        MenuCommand::BringAllToFront => {
            #[cfg(target_os = "macos")]
            multishell_platform::bring_all_to_front();
        }
        MenuCommand::Shortcut(command) => perform_shortcut(command, cx),
        MenuCommand::ChooseTheme(theme) => apply_theme(theme_or_default(theme.id, cx), cx),
        MenuCommand::DebugTools => set_debug_tools_on(!are_debug_tools_on(cx), cx),
        MenuCommand::FullScreen => in_front_window(cx, |window, _| window.toggle_fullscreen()),
        MenuCommand::HiddenFiles => {
            change(cx, |store| {
                let shows = store.workspace().shows_ignored_files;
                store.set_shows_ignored_files(!shows);
            });
        }
        MenuCommand::HideApp => cx.hide(),
        MenuCommand::HideOtherApps => cx.hide_other_apps(),
        MenuCommand::Minimize => in_front_window(cx, |window, _| window.minimize_window()),
        MenuCommand::MinimizeAll => {
            #[cfg(target_os = "macos")]
            multishell_platform::minimize_all();
        }
        MenuCommand::Quit => request_quit(cx),
        MenuCommand::RunAction(action) => {
            let selected = selected_worktree_id(cx).cloned();
            if let Some(worktree) = selected {
                run_action(&action.name, &worktree, cx);
            }
        }
        MenuCommand::Settings => settings::show_from_menu(cx),
        MenuCommand::ShowAllApps => cx.unhide_other_apps(),
        MenuCommand::Zoom => in_front_window(cx, |window, _| window.zoom_window()),
        MenuCommand::ZoomAll => {
            #[cfg(target_os = "macos")]
            multishell_platform::zoom_all();
        }
    }
}

/// `perform` for the command line, whose paste into a pane is not the user's own;
/// see docs/design/terminals/paste-and-drop.md.
pub(crate) fn perform_for_helper(command: MenuCommand, cx: &mut App) {
    let is_paste = matches!(command, MenuCommand::Shortcut(ShortcutCommand::Paste));
    if !is_paste || !paste_from_helper_in_pane(cx) {
        perform_in_main_window(command, cx);
    }
}

/// Whether a pane had the keyboard to paste in.
fn paste_from_helper_in_pane(cx: &mut App) -> bool {
    let panes = open_workspace(cx).map(|workspace| workspace.panes().clone());
    let Some(panes) = panes else {
        return false;
    };
    let mut has_pasted = false;
    in_front_window(cx, |window, cx| {
        let pane = panes.read(cx).pane_with_keyboard(window, cx).cloned();
        if let Some(pane) = pane {
            pane.update(cx, |pane, cx| pane.paste_clipboard_from_helper(cx));
            has_pasted = true;
        }
    });
    has_pasted
}

/// Cmd+1 to Cmd+9, which no menu lists.
pub(crate) fn show_tab_at(position: TabPosition, cx: &mut App) {
    if settings::is_in_front(cx) {
        return;
    }
    with_open_workspace(cx, |workspace, window, cx| {
        workspace.show_tab_at(position, window, cx);
    });
}

/// The close keys close the window in front, not a tab behind it.
fn is_close(command: &MenuCommand) -> bool {
    use ShortcutCommand::{ClosePane, CloseTab};
    matches!(command, MenuCommand::Shortcut(ClosePane | CloseTab))
}

fn perform_shortcut(command: ShortcutCommand, cx: &mut App) {
    use ShortcutCommand::*;
    if let Some(page) = panel_page_of(command) {
        return toggle_pane(page, cx);
    }
    match command {
        ToggleAgentBoard => agents::toggle_board(cx),
        OpenInEditor => {
            if let Some(worktree) = worktree_in_view(cx).cloned() {
                open_worktree_in_editor(&worktree, cx);
            }
        }
        // Drawn in the main window alone, so it would open unseen behind Settings.
        Find | FindNext | FindPrevious | CloseFind | QuickSwitcher | QuickSwitcherCommands
            if settings::is_in_front(cx) => {}
        command => {
            with_open_workspace(cx, |workspace, window, cx| {
                workspace.run_menu_command(command, window, cx);
            });
        }
    }
}

/// The window with the keyboard, else the main one, as for a helper's request.
fn in_front_window(cx: &mut App, act: impl FnOnce(&mut Window, &mut App)) {
    let main = workspace_window(cx).map(AnyWindowHandle::from);
    if let Some(handle) = cx.active_window().or(main) {
        let _closed = handle.update(cx, |_, window, cx| act(window, cx));
    }
}
