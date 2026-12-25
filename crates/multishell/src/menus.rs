//! The menu bar as one table of items, which macOS, the key bindings, the tooltips, the quick
//! switcher and `ui menu` read. See docs/design/shortcuts.md.

mod about;
mod command;
mod facts;
mod performing;
mod table;

use gpui::{Action, App, Global, Menu, MenuItem, OsAction, SystemMenuType, Window};
use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides, ShortcutPlatform};
use multishell_ui::components::text_field;
use multishell_ui::key_binding::OwnedShortcut;

use crate::app::bind_keys;
use crate::project_actions::OfferedAction;
use crate::settings::shortcuts::keystroke_text;
use crate::tabs::ShowTab;
use crate::workspace::Workspace;
pub(crate) use command::{MenuCommand, keys_in_parentheses, shortcuts_in_force};
pub(crate) use facts::{FindInView, MenuFacts, TabInView};
pub(crate) use performing::{menu_items_now, perform, perform_for_helper, show_tab_at};
pub(crate) use table::{ListedMenuItem, choosable_items, listed_items, menu_item_at};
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
pub(crate) const GREYED_KEY_CONTEXT: &str = "GreyedMenuItem";

/// What the menu bar was last drawn from.
struct DrawnMenuBar(MenuFacts);

impl Global for DrawnMenuBar {}

pub(crate) fn init(cx: &mut App) {
    // A key is dispatched while its window is being updated.
    cx.on_action(|run: &RunMenuCommand, cx| {
        let command = run.command.clone();
        cx.defer(move |cx| {
            perform(command, cx);
        });
    });
    cx.on_action(|show: &ShowTab, cx| {
        let position = show.position;
        cx.defer(move |cx| show_tab_at(position, cx));
    });
    let facts = MenuFacts::without_window(cx);
    bind_keys(&facts.shortcuts, &facts.actions, cx);
    draw(facts, cx);
}

/// Draws the bar again where what its items say has changed, and binds every
/// key again where the user changed one or other actions are in force.
pub(crate) fn follow(workspace: &Workspace, window: &Window, cx: &mut App) {
    let Some(DrawnMenuBar(drawn)) = cx.try_global::<DrawnMenuBar>() else {
        return;
    };
    let facts = MenuFacts::of(workspace, window, cx);
    if facts == *drawn {
        return;
    }
    let has_other_keys = facts.shortcuts != drawn.shortcuts || facts.actions != drawn.actions;
    cx.defer(move |cx| {
        if has_other_keys {
            bind_keys(&facts.shortcuts, &facts.actions, cx);
        }
        draw(facts, cx);
    });
}

/// For another keyboard layout, whose Shift makes other characters.
pub(crate) fn bind_keys_again(cx: &mut App) {
    let Some(DrawnMenuBar(drawn)) = cx.try_global::<DrawnMenuBar>() else {
        return;
    };
    let (shortcuts, actions) = (drawn.shortcuts.clone(), drawn.actions.clone());
    bind_keys(&shortcuts, &actions, cx);
}

/// After the keys are bound, as macOS reads an item's from its action's.
fn draw(facts: MenuFacts, cx: &mut App) {
    cx.set_menus(menu_bar(&facts).into_iter().map(drawn_menu));
    #[cfg(target_os = "macos")]
    multishell_platform::name_help_menu();
    cx.set_global(DrawnMenuBar(facts));
}

/// The keys the table gives each command. The actions come first, so a command
/// since given an action's keys has them.
fn commands_with_keys(
    shortcuts: &ShortcutOverrides,
    actions: &[Vec<OfferedAction>],
) -> Vec<(String, MenuCommand)> {
    let facts = MenuFacts {
        shortcuts: shortcuts.clone(),
        ..MenuFacts::default()
    };
    let is_mac = shortcuts.platform() == ShortcutPlatform::Mac;
    let actions = actions.iter().flatten().cloned();
    actions
        .map(MenuCommand::RunAction)
        .chain(listed_items(&facts).into_iter().map(|item| item.command))
        // macOS adds the item itself, which AppKit's own key alone would run.
        .chain(is_mac.then_some(MenuCommand::FullScreen))
        .filter_map(|command| Some((keystroke_text(command.keys(shortcuts)?), command)))
        .collect()
}

/// But the Edit menu's own six, which each view binds for itself: over every
/// view they would take a pane's own.
pub(crate) fn shortcuts(
    shortcuts: &ShortcutOverrides,
    actions: &[Vec<OfferedAction>],
) -> Vec<OwnedShortcut> {
    commands_with_keys(shortcuts, actions)
        .into_iter()
        .filter(|(_, command)| !command.is_for_keyboard_holder())
        .map(|(keys, command)| {
            (
                keys,
                Box::new(RunMenuCommand { command }) as Box<dyn Action>,
            )
        })
        .collect()
}

pub(crate) fn greyed_shortcuts(
    shortcuts: &ShortcutOverrides,
    actions: &[Vec<OfferedAction>],
) -> Vec<OwnedShortcut> {
    commands_with_keys(shortcuts, actions)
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
        MenuCommand::Shortcut(ShortcutCommand::Paste) if item.can_act => {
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
