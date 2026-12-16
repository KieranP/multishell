//! Runs a menu command in the main window, whichever window has the keyboard.

use gpui::{Action, AnyWindowHandle, App, Window};
use multishell_core::model::settings::ShortcutCommand;

use super::about;
use super::command::MenuCommand;
use super::facts::MenuFacts;
use super::table::{ListedMenuItem, listed_items};
use crate::agents;
use crate::components::text_field;
use crate::editor_launch::open_worktree_in_editor;
use crate::files_panel::{PanelPage, toggle_pane};
use crate::quitting::request_quit;
use crate::settings;
use crate::tabs::TabPosition;
use crate::theme::theme_or_default;
use crate::window_requests::apply_theme;
use crate::workspace::{workspace_window, worktree_in_view};
use crate::workspace_state::change;

/// Not from inside an update of the main window, which it reads.
pub(crate) fn menu_items_now(cx: &App) -> Vec<ListedMenuItem> {
    listed_items(&facts_now(cx))
}

fn facts_now(cx: &App) -> MenuFacts {
    workspace_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map(|workspace| MenuFacts::of(workspace, cx))
        .unwrap_or_else(|| MenuFacts::without_window(cx))
}

/// Does nothing where the item is greyed, as its keys are not.
pub(crate) fn perform(command: MenuCommand, cx: &mut App) {
    if closes_settings(command) && settings::is_in_front(cx) {
        return settings::close(cx);
    }
    if !super::facts::can_act(command, &facts_now(cx)) {
        return;
    }
    match command {
        MenuCommand::About => in_front_window(cx, about::show),
        MenuCommand::Shortcut(command) => perform_shortcut(command, cx),
        MenuCommand::ChooseTheme(theme) => apply_theme(theme_or_default(theme.id, cx), cx),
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
        MenuCommand::Quit => request_quit(cx),
        MenuCommand::Settings => settings::show_from_menu(cx),
        MenuCommand::ShowAllApps => cx.unhide_other_apps(),
        MenuCommand::Zoom => in_front_window(cx, |window, _| window.zoom_window()),
    }
}

/// Cmd+1 to Cmd+9, which no menu lists.
pub(super) fn show_tab_at(position: TabPosition, cx: &mut App) {
    if settings::is_in_front(cx) {
        return;
    }
    if let Some(handle) = workspace_window(cx) {
        let _closed = handle.update(cx, |workspace, window, cx| {
            workspace.show_tab_at(position, window, cx);
        });
    }
}

/// The close keys close the window in front, not a tab behind it.
fn closes_settings(command: MenuCommand) -> bool {
    use ShortcutCommand::{ClosePane, CloseTab};
    matches!(command, MenuCommand::Shortcut(ClosePane | CloseTab))
}

fn perform_shortcut(command: ShortcutCommand, cx: &mut App) {
    use ShortcutCommand::*;
    match command {
        Copy => dispatch_in_front(text_field::Copy, cx),
        Cut => dispatch_in_front(text_field::Cut, cx),
        Paste => dispatch_in_front(text_field::Paste, cx),
        SelectAll => dispatch_in_front(text_field::SelectAll, cx),
        ToggleAgentBoard => agents::toggle_board(cx),
        FilesPane => toggle_pane(PanelPage::Files, cx),
        ChangesPane => toggle_pane(PanelPage::Changes, cx),
        SearchPane => toggle_pane(PanelPage::Search, cx),
        OpenInEditor => {
            if let Some(worktree) = worktree_in_view(cx).cloned() {
                open_worktree_in_editor(&worktree, cx);
            }
        }
        // Drawn in the main window alone, so it would open unseen behind Settings.
        Find | FindNext | FindPrevious | CloseFind | QuickSwitcher | QuickSwitcherCommands
            if settings::is_in_front(cx) => {}
        command => {
            if let Some(handle) = workspace_window(cx) {
                let _closed = handle.update(cx, |workspace, window, cx| {
                    workspace.run_menu_command(command, window, cx);
                });
            }
        }
    }
}

fn dispatch_in_front(action: impl Action, cx: &mut App) {
    in_front_window(cx, |window, cx| {
        window.dispatch_action(Box::new(action), cx);
    });
}

/// The window with the keyboard, else the main one, as for a helper's request.
fn in_front_window(cx: &mut App, act: impl FnOnce(&mut Window, &mut App)) {
    let main = workspace_window(cx).map(AnyWindowHandle::from);
    if let Some(handle) = cx.active_window().or(main) {
        let _closed = handle.update(cx, |_, window, cx| act(window, cx));
    }
}
