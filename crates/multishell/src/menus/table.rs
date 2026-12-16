//! The menus' items in order, each with whether it can act and its tick.

use gpui::OperatingSystem;
use multishell_core::model::settings::ShortcutCommand;

use super::command::MenuCommand;
use super::facts::{MenuFacts, can_act, is_checked};
use crate::app::{APP_NAME, shortcut_label};
use crate::settings::SettingsSection;
use crate::settings::shortcuts::groups_of;
use crate::theme::every_theme;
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
    /// finds and the themes. Docs/design/quick-switcher/lists-and-matching.md.
    pub(crate) fn is_for_switcher(&self) -> bool {
        use ShortcutCommand::*;
        match self.command {
            MenuCommand::Shortcut(command) => {
                !self.command.is_clipboard()
                    && !matches!(
                        command,
                        Find | FindNext
                            | FindPrevious
                            | CloseFind
                            | QuickSwitcher
                            | QuickSwitcherCommands
                    )
            }
            MenuCommand::HiddenFiles | MenuCommand::Quit | MenuCommand::Settings => true,
            MenuCommand::ChooseTheme(_)
            | MenuCommand::FullScreen
            | MenuCommand::HideApp
            | MenuCommand::HideOtherApps
            | MenuCommand::Minimize
            | MenuCommand::ShowAllApps
            | MenuCommand::Zoom => false,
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

/// What a later step adds, so no menu shows it yet: TODO.md.
fn is_awaited(command: ShortcutCommand) -> bool {
    use ShortcutCommand::*;
    matches!(command, Redo | ReviewPane | Undo)
}

pub(super) fn menu_bar(facts: &MenuFacts, os: OperatingSystem) -> Vec<MenuTable> {
    let item = |command: MenuCommand| {
        MenuEntry::Item(TableItem {
            title: command.title(),
            command,
            can_act: can_act(command, facts),
            is_checked: is_checked(command, facts),
        })
    };
    let groups = |section: SettingsSection| -> Vec<Vec<MenuEntry>> {
        groups_of(section)
            .iter()
            .map(|commands| {
                commands
                    .iter()
                    .filter(|command| !is_awaited(**command))
                    .map(|command| item(MenuCommand::Shortcut(*command)))
                    .collect()
            })
            .collect()
    };
    let menu = |title: String, groups: Vec<Vec<MenuEntry>>| MenuTable {
        title,
        entries: divided(groups),
    };

    let mut app_groups = vec![vec![item(MenuCommand::Settings)]];
    if os == OperatingSystem::Mac {
        app_groups.push(vec![MenuEntry::Services(t!("menu-services"))]);
        app_groups.push(vec![
            item(MenuCommand::HideApp),
            item(MenuCommand::HideOtherApps),
            item(MenuCommand::ShowAllApps),
        ]);
    }
    app_groups.push(vec![item(MenuCommand::Quit)]);

    let mut edit_groups = groups(SettingsSection::ShortcutsEdit);
    if let Some(mut finds) = edit_groups.pop() {
        let close = finds.split_off(finds.len().saturating_sub(1));
        let find_menu = menu(t!("menu-find"), vec![finds, close]);
        edit_groups.push(vec![MenuEntry::Submenu(find_menu)]);
    }

    let mut view_groups = Vec::new();
    for mut group in groups(SettingsSection::ShortcutsView) {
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
    if os != OperatingSystem::Mac {
        view_groups.push(vec![item(MenuCommand::FullScreen)]);
    }
    let themes = every_theme()
        .into_iter()
        .map(|theme| item(MenuCommand::ChooseTheme(theme.id())))
        .collect();
    view_groups.push(vec![MenuEntry::Submenu(menu(
        t!("menu-theme"),
        vec![themes],
    ))]);

    vec![
        menu(APP_NAME.to_owned(), app_groups),
        menu(t!("menu-file"), groups(SettingsSection::ShortcutsFile)),
        menu(t!("menu-edit"), edit_groups),
        menu(t!("menu-view"), view_groups),
        menu(
            t!("menu-terminal"),
            groups(SettingsSection::ShortcutsTerminal),
        ),
        menu(
            t!("menu-window"),
            vec![vec![item(MenuCommand::Minimize), item(MenuCommand::Zoom)]],
        ),
    ]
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
pub(crate) fn listed_items(facts: &MenuFacts, os: OperatingSystem) -> Vec<ListedMenuItem> {
    let mut listed = Vec::new();
    for (index, menu) in menu_bar(facts, os).into_iter().enumerate() {
        list_menu(menu, Vec::new(), index == 0, os, &mut listed);
    }
    listed
}

fn list_menu(
    menu: MenuTable,
    mut path: Vec<String>,
    is_in_app_menu: bool,
    os: OperatingSystem,
    listed: &mut Vec<ListedMenuItem>,
) {
    path.push(menu.title);
    for entry in menu.entries {
        match entry {
            MenuEntry::Item(item) => listed.push(ListedMenuItem {
                path: path.iter().cloned().chain([item.title]).collect(),
                command: item.command,
                shortcut: item.command.keys(os).map(|keys| shortcut_label(&keys, os)),
                can_act: item.can_act,
                is_checked: item.is_checked,
                is_in_app_menu,
            }),
            MenuEntry::Submenu(menu) => list_menu(menu, path.clone(), is_in_app_menu, os, listed),
            MenuEntry::Divider | MenuEntry::Services(_) => {}
        }
    }
}

/// The first item at `path`, each title with or without its ellipsis.
pub(crate) fn menu_item_at<'a>(
    path: &[String],
    items: &'a [ListedMenuItem],
) -> Option<&'a ListedMenuItem> {
    let without_ellipsis = |title: &str| title.trim_end_matches('…').to_owned();
    let asked: Vec<String> = path.iter().map(|title| without_ellipsis(title)).collect();
    items.iter().find(|item| {
        item.path.len() == asked.len()
            && item
                .path
                .iter()
                .zip(&asked)
                .all(|(title, asked)| without_ellipsis(title) == *asked)
    })
}
