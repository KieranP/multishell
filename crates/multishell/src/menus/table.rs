//! The menus' items in order, each with whether it can act and its tick.

use std::collections::HashSet;

use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides, ShortcutPlatform};

use super::command::MenuCommand;
use super::facts::{MenuFacts, can_act, is_checked};
use super::shortcut_menu::ShortcutMenu;
use crate::app_identity::APP_NAME;
use crate::words::t;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct MenuTable {
    pub(super) title: String,
    pub(super) entries: Vec<MenuEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum MenuEntry {
    Divider,
    Item(TableItem),
    /// Filled by macOS, under its title.
    Services(String),
    Submenu(MenuTable),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TableItem {
    pub(super) title: String,
    pub(super) command: MenuCommand,
    pub(super) can_act: bool,
    pub(super) is_checked: bool,
}

/// An item as the quick switcher and `ui menu` list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedMenuItem {
    /// The menu's title, then each item's.
    pub(crate) path: Vec<String>,
    pub(crate) command: MenuCommand,
    /// The keys as the menu draws them.
    pub(crate) shortcut: Option<String>,
    pub(crate) can_act: bool,
    pub(crate) is_checked: bool,
    pub(crate) is_in_app_menu: bool,
}

impl ListedMenuItem {
    /// Left out of the quick switcher: what every app has, its own two, the
    /// finds and the themes. docs/design/quick-switcher/lists-and-matching.md.
    pub(super) fn is_for_switcher(&self) -> bool {
        use ShortcutCommand::*;
        match &self.command {
            MenuCommand::Shortcut(command) => {
                !self.command.is_for_keyboard_holder()
                    && !matches!(
                        command,
                        Find | FindNext
                            | FindPrevious
                            | CloseFind
                            | QuickSwitcher
                            | QuickSwitcherCommands
                    )
            }
            MenuCommand::About
            | MenuCommand::DebugTools
            | MenuCommand::HiddenFiles
            | MenuCommand::Quit
            | MenuCommand::RunAction(_)
            | MenuCommand::Settings => true,
            MenuCommand::ArrangeInFront
            | MenuCommand::BringAllToFront
            | MenuCommand::ChooseTheme(_)
            | MenuCommand::FullScreen
            | MenuCommand::HideApp
            | MenuCommand::HideOtherApps
            | MenuCommand::Minimize
            | MenuCommand::MinimizeAll
            | MenuCommand::ShowAllApps
            | MenuCommand::Zoom
            | MenuCommand::ZoomAll => false,
        }
    }

    /// The item's title, but a tick's, which names a state and reads wrong in
    /// a row with no unticked box.
    pub(crate) fn switcher_title(&self) -> String {
        match self.command {
            MenuCommand::HiddenFiles => t!("switcher-toggle-hidden-files"),
            _ => self.path.last().cloned().unwrap_or_default(),
        }
    }
}

pub(super) fn menu_bar(facts: &MenuFacts) -> Vec<MenuTable> {
    let is_mac = facts.shortcuts.platform() == ShortcutPlatform::Mac;
    let item = |command: MenuCommand| {
        MenuEntry::Item(TableItem {
            title: command.title(),
            can_act: can_act(&command, facts),
            is_checked: is_checked(&command, facts),
            command,
        })
    };
    let groups = |shortcut_menu: ShortcutMenu| -> Vec<Vec<MenuEntry>> {
        shortcut_menu
            .groups()
            .iter()
            .map(|commands| {
                commands
                    .iter()
                    .map(|command| item(MenuCommand::Shortcut(*command)))
                    .collect()
            })
            .collect()
    };
    let menu = |title: String, groups: Vec<Vec<MenuEntry>>| MenuTable {
        title,
        entries: divided(groups),
    };

    let mut app_groups = vec![
        vec![item(MenuCommand::About)],
        vec![item(MenuCommand::Settings)],
    ];
    if is_mac {
        app_groups.push(vec![MenuEntry::Services(t!("menu-services"))]);
        app_groups.push(vec![
            item(MenuCommand::HideApp),
            item(MenuCommand::HideOtherApps),
            item(MenuCommand::ShowAllApps),
        ]);
    }
    app_groups.push(vec![item(MenuCommand::Quit)]);

    let mut edit_groups = groups(ShortcutMenu::Edit);
    if let Some(mut finds) = edit_groups.pop() {
        let close = finds.split_off(finds.len().saturating_sub(1));
        let find_menu = menu(t!("menu-find"), vec![finds, close]);
        edit_groups.push(vec![MenuEntry::Submenu(find_menu)]);
    }

    let mut view_groups = Vec::new();
    for mut group in groups(ShortcutMenu::View) {
        let is_panes = group.iter().any(|entry| match entry {
            MenuEntry::Item(item) => {
                item.command == MenuCommand::Shortcut(ShortcutCommand::FilesPane)
            }
            _ => false,
        });
        if is_panes {
            group.push(item(MenuCommand::HiddenFiles));
        }
        view_groups.push(group);
    }
    // On macOS AppKit adds the item to View as the menu opens.
    if !is_mac {
        view_groups.push(vec![item(MenuCommand::FullScreen)]);
    }
    let themes = facts
        .themes
        .iter()
        .map(|theme| item(MenuCommand::ChooseTheme(*theme)))
        .collect();
    view_groups.push(vec![MenuEntry::Submenu(menu(
        t!("menu-theme"),
        vec![themes],
    ))]);
    view_groups.push(vec![item(MenuCommand::DebugTools)]);

    let mut terminal_groups = groups(ShortcutMenu::Terminal);
    if !facts.actions.is_empty() {
        let actions = facts.actions.iter().map(|group| {
            let items = group.iter().cloned();
            items.map(|it| item(MenuCommand::RunAction(it))).collect()
        });
        let actions = menu(t!("menu-actions"), actions.collect());
        terminal_groups.push(vec![MenuEntry::Submenu(actions)]);
    }

    let window_groups = if is_mac {
        vec![
            vec![
                item(MenuCommand::Minimize),
                item(MenuCommand::MinimizeAll),
                item(MenuCommand::Zoom),
                item(MenuCommand::ZoomAll),
            ],
            vec![
                item(MenuCommand::BringAllToFront),
                item(MenuCommand::ArrangeInFront),
            ],
        ]
    } else {
        vec![vec![item(MenuCommand::Minimize), item(MenuCommand::Zoom)]]
    };
    let mut menus = vec![
        menu(APP_NAME.to_owned(), app_groups),
        menu(t!("menu-file"), groups(ShortcutMenu::File)),
        menu(t!("menu-edit"), edit_groups),
        menu(t!("menu-view"), view_groups),
        menu(t!("menu-terminal"), terminal_groups),
        menu(t!("menu-window"), window_groups),
    ];
    // Empty: AppKit puts its search field in it.
    if is_mac {
        menus.push(menu(t!("menu-help"), Vec::new()));
    }
    menus
}

fn divided(groups: Vec<Vec<MenuEntry>>) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for group in groups.into_iter().filter(|group| !group.is_empty()) {
        if !entries.is_empty() {
            entries.push(MenuEntry::Divider);
        }
        entries.extend(group);
    }
    entries
}

/// Every item of every menu in order, a submenu's where it stands.
pub(crate) fn listed_items(facts: &MenuFacts) -> Vec<ListedMenuItem> {
    let mut listed = Vec::new();
    for (index, menu) in menu_bar(facts).into_iter().enumerate() {
        list_menu(menu, Vec::new(), index == 0, &facts.shortcuts, &mut listed);
    }
    listed
}

fn list_menu(
    menu: MenuTable,
    mut path: Vec<String>,
    is_in_app_menu: bool,
    shortcuts: &ShortcutOverrides,
    listed: &mut Vec<ListedMenuItem>,
) {
    path.push(menu.title);
    for entry in menu.entries {
        match entry {
            MenuEntry::Item(item) => listed.push(ListedMenuItem {
                path: path.iter().cloned().chain([item.title]).collect(),
                shortcut: item
                    .command
                    .keys(shortcuts)
                    .map(|keys| keys.label(shortcuts.platform())),
                command: item.command,
                can_act: item.can_act,
                is_checked: item.is_checked,
                is_in_app_menu,
            }),
            MenuEntry::Submenu(menu) => {
                list_menu(menu, path.clone(), is_in_app_menu, shortcuts, listed)
            }
            MenuEntry::Divider | MenuEntry::Services(_) => {}
        }
    }
}

/// What the quick switcher offers. `menu_item_at` finds the first item at a path,
/// so a later one is left out, even where the first is greyed.
pub(crate) fn choosable_items(items: Vec<ListedMenuItem>) -> Vec<ListedMenuItem> {
    let mut taken = HashSet::new();
    items
        .into_iter()
        .filter(|item| taken.insert(without_ellipses(&item.path)))
        .filter(|item| item.can_act && item.is_for_switcher())
        .collect()
}

/// The first item at `path`, each title with or without its ellipsis.
pub(crate) fn menu_item_at<'a>(
    path: &[String],
    items: &'a [ListedMenuItem],
) -> Option<&'a ListedMenuItem> {
    let asked = without_ellipses(path);
    items
        .iter()
        .find(|item| without_ellipses(&item.path) == asked)
}

fn without_ellipses(path: &[String]) -> Vec<String> {
    path.iter()
        .map(|title| {
            let bare = title
                .strip_suffix('…')
                .or_else(|| title.strip_suffix("..."));
            bare.unwrap_or(title).to_owned()
        })
        .collect()
}
