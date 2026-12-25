//! A pane's Ghostty keybinds for tabs, splits and the window. Each goes by the menu item or key
//! that does the same, so it asks what that asks. See docs/design/terminals/keybinds.md.

use gpui::{App, Context, Window};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::tabs::TerminalTab;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::SplitAxis;
use multishell_terminal::config::WindowAction;
use multishell_terminal::loaded_settings::queue_settings_reread;

use crate::menus::{MenuCommand, perform, show_tab_at};
use crate::settings;
use crate::tabs::{PanePlace, TabArea, TabPosition};
use crate::workspace::{workspace_window, worktree_in_view};
use crate::workspace_state::saved_workspace;

/// Whether the action can act, which is for `pane` alone to ask while the
/// keyboard would be in it. Deferred, as the key holds the window it acts on.
pub(crate) fn run(action: WindowAction, pane: PaneId, cx: &mut App) -> bool {
    let can_act = !settings::is_in_front(cx)
        && tab_in_front(cx)
            .is_some_and(|tab| tab.focused_session_id == pane && can_act_on(&action, tab, cx));
    if can_act {
        cx.defer(move |cx| act(action, pane, cx));
    }
    can_act
}

fn tab_in_front(cx: &App) -> Option<&TerminalTab> {
    saved_workspace(cx)?.active_tab(worktree_in_view(cx)?)
}

fn can_act_on(action: &WindowAction, tab: &TerminalTab, cx: &App) -> bool {
    let focused = tab.focused_session_id;
    match action {
        WindowAction::StepTab(_) | WindowAction::MoveTab(_) => tabs_in_strip(tab, cx) > 1,
        WindowAction::ShowTab(number) => *number > 0,
        WindowAction::StepPane(_) | WindowAction::EqualizePanes => !tab.root.is_leaf(),
        WindowAction::FocusPaneBeside(direction) => {
            tab.root.pane_beside(focused, *direction).is_some()
        }
        WindowAction::ResizePane { direction, .. } => {
            tab.root.divider_by(focused, direction.axis()).is_some()
        }
        _ => true,
    }
}

fn tabs_in_strip(tab: &TerminalTab, cx: &App) -> usize {
    saved_workspace(cx).map_or(0, |workspace| workspace.tabs_in_group(tab.group_id).len())
}

fn act(action: WindowAction, pane: PaneId, cx: &mut App) {
    if let Some(command) = menu_command(&action) {
        return perform(command, cx);
    }
    match action {
        WindowAction::SplitPane(_) => {
            perform(MenuCommand::Shortcut(split_along_longer_side(pane, cx)), cx);
        }
        // Past the last tab Ghostty shows the last, where this app's own keys show none.
        WindowAction::ShowTab(number) => {
            let count = tab_in_front(cx).map_or(0, |tab| tabs_in_strip(tab, cx));
            show_tab_at(TabPosition::Number(number.min(count)), cx);
        }
        WindowAction::ShowLastTab => show_tab_at(TabPosition::Last, cx),
        WindowAction::RereadGhosttyFile => queue_settings_reread(cx),
        action => in_tab_area(cx, |area, window, cx| match action {
            WindowAction::MoveTab(places) => area.move_tab_in_front(places, cx),
            WindowAction::SetTabTitle(title) => area.title_tab_in_front(&title, window, cx),
            WindowAction::RenameTab => area.begin_renaming_tab_in_front(window, cx),
            WindowAction::FocusPaneBeside(direction) => {
                area.focus_pane_beside(direction, window, cx);
            }
            WindowAction::ResizePane { direction, points } => {
                area.resize_focused_pane(direction, points, cx);
            }
            WindowAction::EqualizePanes => area.equalize_panes(cx),
            _ => {}
        }),
    }
}

fn menu_command(action: &WindowAction) -> Option<MenuCommand> {
    use ShortcutCommand::*;
    let shortcut = match action {
        WindowAction::NewTab => NewTab,
        WindowAction::ClosePane => ClosePane,
        WindowAction::CloseTab => CloseTab,
        WindowAction::StepTab(CycleDirection::Next) => NextTab,
        WindowAction::StepTab(CycleDirection::Previous) => PreviousTab,
        WindowAction::SplitPane(Some(SplitAxis::Horizontal)) => SplitRight,
        WindowAction::SplitPane(Some(SplitAxis::Vertical)) => SplitDown,
        WindowAction::StepPane(CycleDirection::Next) => FocusNextPane,
        WindowAction::StepPane(CycleDirection::Previous) => FocusPreviousPane,
        WindowAction::CommandPalette => QuickSwitcherCommands,
        WindowAction::FullScreen => return Some(MenuCommand::FullScreen),
        WindowAction::Zoom => return Some(MenuCommand::Zoom),
        WindowAction::HideApp => return Some(MenuCommand::HideApp),
        WindowAction::Settings => return Some(MenuCommand::Settings),
        WindowAction::Quit => return Some(MenuCommand::Quit),
        _ => return None,
    };
    Some(MenuCommand::Shortcut(shortcut))
}

fn split_along_longer_side(pane: PaneId, cx: &App) -> ShortcutCommand {
    let workspace = workspace_window(cx).and_then(|handle| handle.read(cx).ok());
    match workspace.map(|workspace| workspace.place_of_pane(pane, cx)) {
        Some(PanePlace::Shown(Some(bounds))) if bounds.size.height > bounds.size.width => {
            ShortcutCommand::SplitDown
        }
        _ => ShortcutCommand::SplitRight,
    }
}

fn in_tab_area(cx: &mut App, act: impl FnOnce(&mut TabArea, &mut Window, &mut Context<TabArea>)) {
    if let Some(handle) = workspace_window(cx) {
        let _closed = handle.update(cx, |workspace, window, cx| {
            if let Some(area) = workspace.tab_area_in_view(cx).cloned() {
                area.update(cx, |area, cx| act(area, window, cx));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_and_hiding_are_the_menus_own_items() {
        assert_eq!(menu_command(&WindowAction::Zoom), Some(MenuCommand::Zoom));
        assert_eq!(
            menu_command(&WindowAction::HideApp),
            Some(MenuCommand::HideApp)
        );
    }
}
