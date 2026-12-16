//! The menu bar as one table of items: words, action, keys, whether each can
//! act now and its tick. macOS draws it; the key bindings, the tooltips, the
//! quick switcher and `ui menu` read it too. See Docs/design/shortcuts.md.

mod command;
mod facts;
mod performing;
mod table;

use gpui::{Action, App, Global, Menu, MenuItem, OperatingSystem, OsAction, SystemMenuType};
use multishell_core::model::settings::ShortcutCommand;

use crate::app::{bind_keys_everywhere, bind_keys_in};
use crate::components::text_field;
use crate::tabs::{ShowTab, show_tab_shortcuts};
use crate::workspace::Workspace;
pub(crate) use command::{MenuCommand, command_keys, command_keys_label};
pub(crate) use facts::{FindState, MenuFacts, TabInView};
use performing::show_tab_at;
pub(crate) use performing::{menu_items_now, perform};
pub(crate) use table::{ListedMenuItem, listed_items, menu_item_at};
use table::{MenuEntry, MenuTable, menu_bar};

/// What a menu item or its keys run, wherever the keyboard is.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = menus, no_json)]
pub(crate) struct RunMenuCommand {
    pub(crate) command: MenuCommand,
}

/// A greyed item's action. Nothing listens for it, which is what AppKit
/// greys an item by; GPUI's own `disabled` does not survive its validation.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = menus, no_json)]
struct GreyedMenuItem {
    command: MenuCommand,
}

/// No view has it: a greyed item is bound so that its menu draws its keys.
const GREYED_KEY_CONTEXT: &str = "GreyedMenuItem";

/// What the menu bar was last drawn from.
struct DrawnMenuBar {
    os: OperatingSystem,
    facts: MenuFacts,
}

impl Global for DrawnMenuBar {}

pub(crate) fn init(os: OperatingSystem, cx: &mut App) {
    // A key is dispatched while its window is being updated.
    cx.on_action(|run: &RunMenuCommand, cx| {
        let command = run.command;
        cx.defer(move |cx| {
            perform(command, cx);
        });
    });
    cx.on_action(|show: &ShowTab, cx| {
        let position = show.position;
        cx.defer(move |cx| show_tab_at(position, cx));
    });
    bind_keys_everywhere(shortcuts(os), cx);
    bind_keys_everywhere(show_tab_shortcuts(), cx);
    bind_keys_in(GREYED_KEY_CONTEXT, greyed_shortcuts(os), cx);
    draw(os, MenuFacts::default(), cx);
}

/// Draws the bar again where what its items say has changed.
pub(crate) fn follow(workspace: &Workspace, cx: &mut App) {
    let Some(drawn) = cx.try_global::<DrawnMenuBar>() else {
        return;
    };
    let os = drawn.os;
    let facts = MenuFacts::of(workspace, cx);
    if facts != drawn.facts {
        cx.defer(move |cx| draw(os, facts, cx));
    }
}

fn draw(os: OperatingSystem, facts: MenuFacts, cx: &mut App) {
    cx.set_menus(menu_bar(&facts, os).into_iter().map(drawn_menu));
    cx.set_global(DrawnMenuBar { os, facts });
}

/// The keys the table gives a command, but the Edit menu's own six, which each
/// view binds for itself: over every view they would take a pane's own.
fn commands_with_keys(os: OperatingSystem) -> Vec<(String, MenuCommand)> {
    listed_items(&MenuFacts::default(), os)
        .into_iter()
        .map(|item| item.command)
        // macOS adds the item itself, which AppKit's own key alone would run.
        .chain((os == OperatingSystem::Mac).then_some(MenuCommand::FullScreen))
        .filter(|command| !command.is_for_keyboard_holder())
        .filter_map(|command| Some((command.keys(os)?, command)))
        .collect()
}

pub(crate) fn shortcuts(os: OperatingSystem) -> Vec<(String, Box<dyn Action>)> {
    commands_with_keys(os)
        .into_iter()
        .map(|(keys, command)| {
            (
                keys,
                Box::new(RunMenuCommand { command }) as Box<dyn Action>,
            )
        })
        .collect()
}

fn greyed_shortcuts(os: OperatingSystem) -> Vec<(String, Box<dyn Action>)> {
    commands_with_keys(os)
        .into_iter()
        .map(|(keys, command)| {
            (
                keys,
                Box::new(GreyedMenuItem { command }) as Box<dyn Action>,
            )
        })
        .collect()
}

fn drawn_menu(menu: MenuTable) -> Menu {
    Menu::new(menu.title).items(menu.entries.into_iter().map(drawn_entry))
}

fn drawn_entry(entry: MenuEntry) -> MenuItem {
    let item = match entry {
        MenuEntry::Divider => return MenuItem::separator(),
        MenuEntry::Submenu(menu) => return MenuItem::submenu(drawn_menu(menu)),
        MenuEntry::Services(title) => {
            return MenuItem::os_submenu(title, SystemMenuType::Services);
        }
        MenuEntry::Item(item) => item,
    };
    let command = item.command;
    let drawn = match command {
        MenuCommand::Shortcut(ShortcutCommand::Cut) => {
            MenuItem::os_action(item.title, text_field::Cut, OsAction::Cut)
        }
        MenuCommand::Shortcut(ShortcutCommand::Copy) => {
            MenuItem::os_action(item.title, text_field::Copy, OsAction::Copy)
        }
        MenuCommand::Shortcut(ShortcutCommand::Paste) => {
            MenuItem::os_action(item.title, text_field::Paste, OsAction::Paste)
        }
        MenuCommand::Shortcut(ShortcutCommand::SelectAll) => {
            MenuItem::os_action(item.title, text_field::SelectAll, OsAction::SelectAll)
        }
        MenuCommand::Shortcut(ShortcutCommand::Undo) => {
            MenuItem::os_action(item.title, text_field::Undo, OsAction::Undo)
        }
        MenuCommand::Shortcut(ShortcutCommand::Redo) => {
            MenuItem::os_action(item.title, text_field::Redo, OsAction::Redo)
        }
        command if item.can_act => MenuItem::action(item.title, RunMenuCommand { command }),
        command => MenuItem::action(item.title, GreyedMenuItem { command }),
    };
    drawn.checked(item.is_checked).disabled(!item.can_act)
}

#[cfg(test)]
mod tests;
