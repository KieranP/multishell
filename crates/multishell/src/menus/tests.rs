use std::collections::HashSet;

use gpui::{Focusable, OwnedMenu, OwnedMenuItem, VisualTestContext, WindowHandle};
use multishell_core::model::settings::{KeyCombination, ShortcutOverride};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::SplitAxis;
use multishell_core::store::WorkspaceStore;
#[cfg(target_os = "macos")]
use multishell_ui::clipboard;
use multishell_ui::keyboard_layout::us_layout_for_test;

use super::command::ListedTheme;
use super::facts::can_act;
use super::*;
use crate::detail_cover::{DetailCover, shown_cover};
use crate::files_panel::PanelPage;
use crate::find::HasFindBar;
use crate::window_requests::write_global_setting;
use crate::workspace::tests::{activated, store_with_one_project, update_pane, window_over};
use crate::workspace_state::saved_workspace;

const REPOSITORY: &str = "/repos/demo";

fn path(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn paths(items: &[ListedMenuItem]) -> Vec<String> {
    items.iter().map(|item| item.path.join(" > ")).collect()
}

const THEMES: [ListedTheme; 3] = [
    ListedTheme {
        id: "multishell.dark",
        name: "Multishell Dark",
    },
    ListedTheme {
        id: "nord",
        name: "Nord",
    },
    ListedTheme {
        id: "mine",
        name: "Mine",
    },
];

fn facts_on(platform: ShortcutPlatform) -> MenuFacts {
    MenuFacts {
        shortcuts: ShortcutOverrides::on(platform),
        ..MenuFacts::default()
    }
}

fn facts_with_themes() -> MenuFacts {
    MenuFacts {
        themes: THEMES.to_vec(),
        ..facts_on(ShortcutPlatform::Mac)
    }
}

fn facts_with(tab: TabInView) -> MenuFacts {
    MenuFacts {
        has_project: true,
        has_worktree_in_view: true,
        tab: Some(tab),
        ..MenuFacts::default()
    }
}

fn acting(facts: &MenuFacts) -> HashSet<ShortcutCommand> {
    ShortcutCommand::ALL
        .iter()
        .copied()
        .filter(|command| can_act(&MenuCommand::Shortcut(*command), facts))
        .collect()
}

#[test]
fn the_bar_lists_each_menu_and_item_in_order() {
    let listed = paths(&listed_items(&facts_with_themes()));
    let but_themes: Vec<&str> = listed
        .iter()
        .map(String::as_str)
        .filter(|path| !path.starts_with("View > Theme"))
        .collect();
    assert_eq!(
        but_themes,
        [
            "Multishell > About Multishell",
            "Multishell > Settings…",
            "Multishell > Hide Multishell",
            "Multishell > Hide Others",
            "Multishell > Show All",
            "Multishell > Quit Multishell",
            "File > New Project…",
            "File > New Worktree…",
            "File > New Tab",
            "File > New Shell Tab",
            "File > New Agent Tab",
            "File > Open in Editor",
            "File > Close Pane",
            "File > Close Tab",
            "Edit > Undo",
            "Edit > Redo",
            "Edit > Cut",
            "Edit > Copy",
            "Edit > Paste",
            "Edit > Select All",
            "Edit > Find > Find…",
            "Edit > Find > Find Next",
            "Edit > Find > Find Previous",
            "Edit > Find > Close Find",
            "View > Agents Dashboard",
            "View > Files Pane",
            "View > Search Pane",
            "View > Changes Pane",
            "View > Review Pane",
            "View > Show Hidden Files",
            "View > Quick Switcher…",
            "View > Quick Switcher Commands…",
            "View > Filter Projects",
            "View > Enable Debug Tools",
            "Terminal > Split Right",
            "Terminal > Split Down",
            "Terminal > Focus Next Pane",
            "Terminal > Focus Previous Pane",
            "Terminal > Next Tab",
            "Terminal > Previous Tab",
            "Terminal > Move Tab to New Group",
            "Terminal > Focus Next Group",
            "Terminal > Focus Previous Group",
            "Window > Minimize",
            "Window > Minimize All",
            "Window > Zoom",
            "Window > Zoom All",
            "Window > Bring All to Front",
            "Window > Arrange in Front",
        ]
    );
    assert!(listed.contains(&"View > Theme > Multishell Dark".to_owned()));
}

#[test]
fn linux_lists_full_screen_and_none_of_the_items_macos_alone_has() {
    let listed = paths(&listed_items(&facts_on(ShortcutPlatform::Linux)));
    assert!(listed.contains(&"View > Enter Full Screen".to_owned()));
    assert!(!listed.iter().any(|path| path.contains("Hide Others")));
    assert!(!listed.iter().any(|path| path.contains("Bring All")));
    for mac_only in ["Minimize All", "Zoom All", "Arrange in Front"] {
        assert!(
            !listed.iter().any(|path| path.contains(mac_only)),
            "{mac_only}"
        );
    }
}

#[test]
fn an_item_is_found_with_or_without_its_ellipsis_and_nothing_else_is() {
    let items = listed_items(&facts_on(ShortcutPlatform::Mac));
    let command =
        |words: &[&str]| menu_item_at(&path(words), &items).map(|item| item.command.clone());
    let find = Some(MenuCommand::Shortcut(ShortcutCommand::Find));
    assert_eq!(command(&["Edit", "Find", "Find…"]), find);
    assert_eq!(command(&["Edit", "Find", "Find..."]), find);
    assert_eq!(command(&["Edit", "Find", "Find"]), find);
    assert_eq!(command(&["Edit", "Find"]), None);
    assert_eq!(command(&["View", "Nothing"]), None);
    assert_eq!(command(&["View"]), None);
    assert_eq!(command(&[]), None);
}

#[test]
fn with_no_window_only_what_needs_no_worktree_acts() {
    use ShortcutCommand::*;
    assert_eq!(
        acting(&MenuFacts::default()),
        HashSet::from([
            Copy,
            Cut,
            FilterProjects,
            NewProject,
            Paste,
            QuickSwitcher,
            QuickSwitcherCommands,
            Redo,
            SelectAll,
            ToggleAgentBoard,
            Undo,
        ])
    );
}

#[test]
fn each_tab_command_acts_only_where_the_tab_in_view_has_what_it_needs() {
    use ShortcutCommand::*;
    let file = facts_with(TabInView::default());
    let acts = |facts: &MenuFacts, command| can_act(&MenuCommand::Shortcut(command), facts);
    for command in [
        NewTab,
        NewShellTab,
        NewAgentTab,
        OpenInEditor,
        CloseTab,
        ClosePane,
    ] {
        assert!(acts(&file, command), "{command:?}");
    }
    for (command, tab) in [
        (
            SplitRight,
            TabInView {
                is_terminal: true,
                ..TabInView::default()
            },
        ),
        (
            FocusNextPane,
            TabInView {
                is_split: true,
                ..TabInView::default()
            },
        ),
        (
            NextTab,
            TabInView {
                has_neighbour: true,
                ..TabInView::default()
            },
        ),
        (
            MoveTabToNewGroup,
            TabInView {
                has_neighbour: true,
                ..TabInView::default()
            },
        ),
        (
            FocusPreviousGroup,
            TabInView {
                has_other_group: true,
                ..TabInView::default()
            },
        ),
        (
            Find,
            TabInView {
                find: Some(FindInView { is_bar_up: false }),
                ..TabInView::default()
            },
        ),
        (
            FindNext,
            TabInView {
                find: Some(FindInView { is_bar_up: true }),
                ..TabInView::default()
            },
        ),
    ] {
        assert!(!acts(&file, command), "{command:?}");
        assert!(acts(&facts_with(tab), command), "{command:?}");
    }
}

#[test]
fn under_a_dialog_only_what_goes_to_the_keyboard_and_the_apps_own_items_act() {
    use ShortcutCommand::*;
    let facts = MenuFacts {
        is_held_by_dialog: true,
        ..facts_with(TabInView::default())
    };
    assert_eq!(
        acting(&facts),
        HashSet::from([Copy, Cut, Paste, Redo, SelectAll, Undo])
    );
    assert!(can_act(&MenuCommand::Quit, &facts));
}

#[test]
fn the_page_shown_the_hidden_files_and_the_theme_chosen_are_ticked() {
    let facts = MenuFacts {
        shown_page: Some(PanelPage::Changes),
        shows_hidden_files: true,
        theme: Some("nord"),
        ..facts_with_themes()
    };
    let ticked: Vec<String> = listed_items(&facts)
        .into_iter()
        .filter(|item| item.is_checked)
        .map(|item| item.path.join(" > "))
        .collect();
    assert_eq!(
        ticked,
        [
            "View > Changes Pane",
            "View > Show Hidden Files",
            "View > Theme > Nord"
        ]
    );
}

#[test]
fn items_draw_the_keys_core_gives_them_on_a_mac_and_ghosttys_linux_ones_elsewhere() {
    let keys = |words: &[&str], platform| {
        let items = listed_items(&facts_on(platform));
        menu_item_at(&path(words), &items).unwrap().shortcut.clone()
    };
    for (words, mac, linux) in [
        (["Multishell", "Quit Multishell"], "⌘Q", "Ctrl+Shift+Q"),
        (["File", "New Worktree…"], "⌘N", "Ctrl+Shift+N"),
        (["Terminal", "Focus Next Group"], "⌥⌘→", "Ctrl+Alt+Right"),
        (["Terminal", "Next Tab"], "⌃⇥", "Ctrl+Tab"),
        (["Edit", "Undo"], "⌘Z", "Ctrl+Z"),
        (["Edit", "Redo"], "⇧⌘Z", "Ctrl+Shift+Z"),
    ] {
        assert_eq!(keys(&words, ShortcutPlatform::Mac).as_deref(), Some(mac));
        assert_eq!(
            keys(&words, ShortcutPlatform::Linux).as_deref(),
            Some(linux)
        );
    }
    assert_eq!(keys(&["Window", "Zoom"], ShortcutPlatform::Mac), None);
    assert_eq!(
        keys(&["Window", "Minimize All"], ShortcutPlatform::Mac).as_deref(),
        Some("⌥⌘M")
    );
}

#[test]
fn every_default_is_the_same_keys_once_spelled_for_gpui_and_read_back() {
    for (platform, os) in [
        (ShortcutPlatform::Mac, gpui::OperatingSystem::Mac),
        (ShortcutPlatform::Linux, gpui::OperatingSystem::Linux),
    ] {
        for &command in ShortcutCommand::ALL {
            let Some(keys) = command.default_keys(platform) else {
                continue;
            };
            let text = keystroke_text(keys);
            let typed = gpui::Keystroke::parse_with_os(&text, os).unwrap();
            assert_eq!(combination_of(&typed), Some(keys), "{command:?}");
        }
    }
}

#[test]
fn the_switcher_leaves_out_editing_finding_themes_its_own_two_and_what_every_app_has() {
    let items = listed_items(&facts_with_themes());
    let titles: Vec<String> = items
        .iter()
        .filter(|item| item.is_for_switcher())
        .map(ListedMenuItem::switcher_title)
        .collect();
    for kept in [
        "Settings…",
        "Quit Multishell",
        "New Tab",
        "Toggle Hidden Files",
        "Enable Debug Tools",
    ] {
        assert!(titles.iter().any(|title| title == kept), "{kept}");
    }
    for left_out in [
        "Copy",
        "Undo",
        "Find…",
        "Multishell Dark",
        "Quick Switcher…",
        "Hide Others",
        "Minimize",
        "Minimize All",
        "Zoom All",
        "Arrange in Front",
    ] {
        assert!(!titles.iter().any(|title| title == left_out), "{left_out}");
    }
}

struct Opened {
    _folder: tempfile::TempDir,
    window: WindowHandle<Workspace>,
    cx: VisualTestContext,
}

/// The repository in view, the Mac's menus bound.
fn opened(prepare: impl FnOnce(&mut WorkspaceStore)) -> Opened {
    let (folder, mut store) = store_with_one_project();
    store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
    prepare(&mut store);
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    cx.update(init);
    let cx = activated(cx, window);
    Opened {
        _folder: folder,
        window,
        cx,
    }
}

fn open_terminal(store: &mut WorkspaceStore) {
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
}

impl Opened {
    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn focus_sidebar_filter(&mut self) {
        self.press("alt-cmd-p");
        assert!(!self.tabs_have_keyboard());
    }

    fn switcher_commands(&mut self) -> Vec<String> {
        let command = ShortcutCommand::QuickSwitcherCommands;
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.run_menu_command(command, window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |switcher, cx| switcher.results(cx).listed_titles())
            })
            .unwrap()
    }

    fn tabs_have_keyboard(&mut self) -> bool {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let area = workspace.tab_area_in_view(cx).unwrap();
                area.focus_handle(cx).contains_focused(window, cx)
            })
            .unwrap()
    }

    fn tab_and_pane_counts(&mut self) -> (usize, usize) {
        self.cx.update(|_, cx| {
            let saved = saved_workspace(cx).unwrap();
            (saved.tabs.len(), saved.sessions.len())
        })
    }

    fn drawn(&mut self, menu: &str, title: &str) -> (bool, bool) {
        let menus = self.cx.update(|_, cx| cx.get_menus().unwrap());
        let find = |menus: &[OwnedMenu]| {
            menus
                .iter()
                .find(|it| it.name.as_ref() == menu)
                .unwrap()
                .items
                .iter()
                .find_map(|item| match item {
                    OwnedMenuItem::Action {
                        name,
                        action,
                        checked,
                        ..
                    } if name == title => Some((action.as_any().is::<RunMenuCommand>(), *checked)),
                    _ => None,
                })
        };
        find(&menus).unwrap()
    }
}

#[test]
fn tab_and_pane_keys_act_on_the_tab_in_view_from_the_sidebar_and_take_the_keyboard_there() {
    let mut opened = opened(open_terminal);

    opened.focus_sidebar_filter();
    opened.press("cmd-t");
    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
    assert!(opened.tabs_have_keyboard());

    opened.focus_sidebar_filter();
    opened.press("cmd-d");
    assert_eq!(opened.tab_and_pane_counts(), (2, 3));
    assert!(opened.tabs_have_keyboard());

    opened.focus_sidebar_filter();
    opened.press("cmd-shift-w");
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));
}

#[test]
fn the_find_keys_act_on_the_tab_in_view_from_the_sidebar() {
    let mut opened = opened(open_terminal);
    let bar_is_up = |opened: &mut Opened| {
        opened
            .window
            .update(&mut opened.cx, |workspace, window, cx| {
                let area = workspace.tab_area_in_view(cx).unwrap();
                let tab = area.read(cx).tab_in_view(window, cx).unwrap();
                tab.find.unwrap()
            })
            .unwrap()
            .is_bar_up
    };

    opened.focus_sidebar_filter();
    opened.press("cmd-f");
    assert!(bar_is_up(&mut opened));
    opened.cx.simulate_input("x");
    let pane = opened
        .cx
        .update(|_, cx| saved_workspace(cx).unwrap().sessions[0].id);
    let typed = update_pane(opened.window, pane, &mut opened.cx, |pane, _, _| {
        pane.find_bar_text().map(str::to_owned)
    });
    assert_eq!(typed.as_deref(), Some("x"));

    opened.focus_sidebar_filter();
    opened.press("alt-cmd-f");
    assert!(!bar_is_up(&mut opened));
}

#[test]
fn under_a_sheet_the_tab_keys_leave_the_tabs_behind_it_alone() {
    let mut opened = opened(open_terminal);
    opened.press("cmd-n");
    let is_sheet_up = |opened: &mut Opened| {
        opened
            .window
            .update(&mut opened.cx, |workspace, _, _| workspace.is_sheet_up())
            .unwrap()
    };
    assert!(is_sheet_up(&mut opened));

    for key in ["cmd-w", "cmd-t"] {
        opened.press(key);
        assert_eq!(opened.tab_and_pane_counts(), (1, 1), "{key}");
    }
}

#[test]
fn with_the_agents_dashboard_over_the_tabs_their_keys_do_nothing() {
    let mut opened = opened(open_terminal);
    opened.press("cmd-shift-a");
    let cover = opened.cx.update(|_, cx| shown_cover(cx));
    assert_eq!(cover, Some(DetailCover::AgentsDashboard));

    for key in ["cmd-w", "cmd-t"] {
        opened.press(key);
        assert_eq!(opened.tab_and_pane_counts(), (1, 1), "{key}");
    }
}

#[test]
fn the_numbered_keys_show_that_tab_from_the_sidebar() {
    let mut opened = opened(|store| {
        open_terminal(store);
        open_terminal(store);
    });
    let shown_position = |opened: &mut Opened| {
        opened.cx.update(|_, cx| {
            let saved = saved_workspace(cx).unwrap();
            let worktree = WorktreeId::new(REPOSITORY);
            let shown = saved.active_tab(&worktree).unwrap().id;
            saved.tabs.iter().position(|tab| tab.id == shown)
        })
    };
    assert_eq!(shown_position(&mut opened), Some(1));

    opened.focus_sidebar_filter();
    opened.press("secondary-1");
    assert_eq!(shown_position(&mut opened), Some(0));
}

#[test]
fn the_debug_tools_item_turns_them_on_and_off_and_is_ticked_while_on() {
    let mut opened = opened(open_terminal);
    let item = ("View", "Enable Debug Tools");
    assert_eq!(opened.drawn(item.0, item.1), (true, false));

    for is_on in [true, false] {
        opened
            .cx
            .update(|_, cx| perform(MenuCommand::DebugTools, cx));
        opened.cx.run_until_parked();
        assert_eq!(opened.drawn(item.0, item.1), (true, is_on));
    }
}

#[test]
fn the_bar_is_drawn_again_as_an_item_greys_or_ticks() {
    let mut opened = opened(open_terminal);
    assert_eq!(opened.drawn("Terminal", "Focus Next Pane"), (false, false));
    assert_eq!(opened.drawn("View", "Show Hidden Files"), (true, true));

    opened.press("cmd-d");
    opened
        .cx
        .update(|_, cx| perform(MenuCommand::HiddenFiles, cx));
    opened.cx.run_until_parked();

    assert_eq!(opened.drawn("Terminal", "Focus Next Pane"), (true, false));
    assert_eq!(opened.drawn("View", "Show Hidden Files"), (true, false));
}

#[test]
fn the_macs_bar_ends_in_a_help_menu_for_appkit_to_fill() {
    let mut opened = opened(open_terminal);
    let menus = opened.cx.update(|_, cx| cx.get_menus().unwrap());
    let help = menus.last().unwrap();
    assert_eq!(help.name.as_ref(), "Help");
    assert!(help.items.is_empty());
    assert_eq!(
        menu_bar(&facts_on(ShortcutPlatform::Linux))
            .last()
            .unwrap()
            .title,
        "Window"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn paste_is_greyed_with_its_keys_until_the_clipboard_holds_something_it_takes() {
    let mut opened = opened(open_terminal);
    opened.press("secondary-1");
    let bar_greys_paste = |opened: &mut Opened| {
        let menus = opened.cx.update(|_, cx| cx.get_menus().unwrap());
        let edit = menus.iter().find(|it| it.name.as_ref() == "Edit").unwrap();
        edit.items.iter().any(|item| match item {
            OwnedMenuItem::Action { name, action, .. } => {
                name == "Paste" && action.as_any().is::<GreyedMenuItem>()
            }
            _ => false,
        })
    };
    let look = |opened: &mut Opened| {
        opened.cx.update(|_, cx| clipboard::look(cx));
        opened.cx.run_until_parked();
    };

    look(&mut opened);
    assert!(bar_greys_paste(&mut opened));
    let keys = greyed_shortcuts(&ShortcutOverrides::on(ShortcutPlatform::Mac), &[]);
    assert!(keys.iter().any(|(keys, _)| keys == "cmd-v"));

    opened
        .cx
        .update(|_, cx| clipboard::copy_text("word".to_owned(), cx));
    opened.cx.run_until_parked();
    assert!(!bar_greys_paste(&mut opened));
    look(&mut opened);
    assert!(!bar_greys_paste(&mut opened));
}

#[cfg(target_os = "macos")]
#[test]
fn the_paste_keys_paste_what_another_app_copied_while_the_item_is_still_greyed() {
    let mut opened = opened(open_terminal);
    opened.cx.update(|_, cx| clipboard::look(cx));
    opened.focus_sidebar_filter();
    opened
        .cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("demo".to_owned()));
    assert!(
        opened
            .cx
            .update(|_, cx| clipboard::has_nothing_to_paste(cx))
    );

    opened.press("secondary-v");
    opened.cx.simulate_input("!");
    opened.press("secondary-a secondary-c");

    let copied = opened.cx.read_from_clipboard().unwrap().text();
    assert_eq!(copied.as_deref(), Some("demo!"));
}

#[test]
fn a_menu_click_reaches_the_tab_in_view_where_nothing_has_the_keyboard() {
    let mut opened = opened(|store| {
        let tab = store
            .open_tab(&WorktreeId::new(REPOSITORY), None, None)
            .unwrap()
            .id;
        store.split_focused_pane(tab, SplitAxis::Horizontal);
    });
    opened.cx.update(|window, cx| {
        window.blur(cx);
    });
    opened.cx.dispatch_action(RunMenuCommand {
        command: MenuCommand::Shortcut(ShortcutCommand::ClosePane),
    });
    opened.cx.run_until_parked();
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));
}

#[test]
fn new_agent_tab_with_no_agent_chosen_says_where_one_is() {
    let mut opened = opened(open_terminal);
    opened.press("alt-cmd-t");
    let (title, message) = opened.cx.pending_prompt().unwrap();
    assert_eq!(title, "No agent chosen");
    assert!(message.contains("Settings > Agents"));
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));
}

#[test]
fn with_settings_in_front_close_tab_closes_it_and_find_and_the_switcher_stay_shut() {
    let mut opened = opened(open_terminal);
    opened.press("cmd-,");
    let settings = opened.cx.update(|_, cx| {
        let main = opened.window.window_id();
        let other = cx.windows().into_iter().find(|it| it.window_id() != main);
        other.unwrap()
    });
    let mut settings_cx = VisualTestContext::from_window(settings, &opened.cx);
    settings_cx.update(|window, _| window.activate_window());
    settings_cx.run_until_parked();

    settings_cx.simulate_keystrokes("cmd-p cmd-f cmd-shift-w");
    settings_cx.run_until_parked();

    let (switcher_is_up, find) = opened
        .window
        .update(&mut opened.cx, |workspace, window, cx| {
            let area = workspace.tab_area_in_view(cx).unwrap();
            let tab = area.read(cx).tab_in_view(window, cx).unwrap();
            (workspace.quick_switcher().is_some(), tab.find)
        })
        .unwrap();
    assert!(!switcher_is_up);
    assert_eq!(find, Some(FindInView { is_bar_up: false }));
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));
    assert_eq!(opened.cx.update(|_, cx| cx.windows().len()), 1);
}

fn changed(store: &mut WorkspaceStore, command: ShortcutCommand, spelling: &str) {
    let mut shortcuts = store.workspace().shortcut_overrides.clone();
    let keys = KeyCombination::from_spelling(spelling).unwrap();
    shortcuts.set(Some(ShortcutOverride::Keys(keys)), command);
    store.set_shortcut_overrides(shortcuts);
}

#[test]
fn keys_taken_from_another_commands_default_run_the_one_they_were_given_to() {
    let mut opened = opened(|store| {
        open_terminal(store);
        changed(store, ShortcutCommand::SplitRight, "cmd+t");
    });
    opened.press("cmd-t");
    assert_eq!(opened.tab_and_pane_counts(), (1, 2));
    opened.press("cmd-d");
    assert_eq!(opened.tab_and_pane_counts(), (1, 2));

    let items = opened.cx.update(|_, cx| menu_items_now(cx));
    let keys = |words: &[&str]| menu_item_at(&path(words), &items).unwrap().shortcut.clone();
    assert_eq!(keys(&["Terminal", "Split Right"]).as_deref(), Some("⌘T"));
    assert_eq!(keys(&["File", "New Tab"]), None);
}

#[test]
fn a_command_given_a_tabs_number_has_it() {
    let mut opened = opened(|store| {
        open_terminal(store);
        changed(store, ShortcutCommand::SplitRight, "cmd+1");
    });
    opened.press("cmd-1");
    assert_eq!(opened.tab_and_pane_counts(), (1, 2));
}

#[test]
fn keys_changed_or_removed_in_settings_hold_at_once() {
    let mut opened = opened(open_terminal);
    let set = |opened: &mut Opened, value: &str| {
        opened
            .cx
            .update(|_, cx| write_global_setting("shortcuts.new-tab", value, cx))
            .unwrap();
        opened.cx.run_until_parked();
    };
    opened.press("cmd-k");
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));

    set(&mut opened, "cmd+k");
    opened.press("cmd-k");
    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
    opened.press("cmd-t");
    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
    assert_eq!(opened.menu_bar_keys_for(ShortcutCommand::NewTab), ["cmd-k"]);

    set(&mut opened, "none");
    opened.press("cmd-k");
    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
    assert!(opened.menu_bar_keys_for(ShortcutCommand::NewTab).is_empty());

    set(&mut opened, "");
    opened.press("cmd-t");
    assert_eq!(opened.tab_and_pane_counts(), (3, 3));
}

#[test]
fn a_key_saved_with_shift_runs_on_the_character_shift_makes_and_its_menu_draws_the_key() {
    let mut opened = opened(open_terminal);
    opened.cx.update(|_, cx| {
        cx.set_global(us_layout_for_test());
        write_global_setting("shortcuts.new-tab", "cmd+shift+[", cx).unwrap();
    });
    opened.cx.run_until_parked();

    opened.press("cmd-{");

    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
    let drawn = opened.menu_bar_keys_for(ShortcutCommand::NewTab);
    assert_eq!(drawn.first().map(String::as_str), Some("cmd-shift-["));
}

#[test]
fn a_character_shift_makes_saved_as_the_key_still_runs_its_command() {
    let mut opened = opened(|store| {
        open_terminal(store);
        changed(store, ShortcutCommand::NewTab, "cmd+{");
    });
    opened.cx.update(|_, cx| {
        cx.set_global(us_layout_for_test());
        bind_keys_again(cx);
    });

    opened.press("cmd-{");

    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
}

impl Opened {
    fn menu_bar_keys_for(&mut self, command: ShortcutCommand) -> Vec<String> {
        let command = MenuCommand::Shortcut(command);
        self.cx.update(|_, cx| {
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            keymap
                .bindings_for_action(&RunMenuCommand { command })
                .flat_map(|binding| binding.keystrokes())
                .map(|keystroke| keystroke.inner().unparse(gpui::OperatingSystem::Mac))
                .collect()
        })
    }
}

#[test]
fn a_text_field_and_a_pane_keep_their_own_keys_once_a_command_changes() {
    let mut opened = opened(open_terminal);
    opened
        .cx
        .update(|_, cx| write_global_setting("shortcuts.new-tab", "ctrl+r", cx))
        .unwrap();
    opened.cx.run_until_parked();

    opened.focus_sidebar_filter();
    opened.cx.simulate_input("demo");
    opened.press("secondary-a secondary-x");
    let copied = |opened: &mut Opened| opened.cx.read_from_clipboard().unwrap().text();
    assert_eq!(copied(&mut opened).as_deref(), Some("demo"));

    opened.press("secondary-1");
    let pane = opened
        .cx
        .update(|_, cx| saved_workspace(cx).unwrap().sessions[0].id);
    update_pane(opened.window, pane, &mut opened.cx, |pane, _, cx| {
        pane.print_for_test("built", cx)
    });
    opened.cx.run_until_parked();
    let pane_keys = match ShortcutPlatform::CURRENT {
        ShortcutPlatform::Linux => "ctrl-shift-a ctrl-shift-c",
        ShortcutPlatform::Mac => "cmd-a cmd-c",
    };
    opened.press(pane_keys);
    assert!(copied(&mut opened).unwrap().contains("built"));

    opened.press("ctrl-r");
    assert_eq!(opened.tab_and_pane_counts(), (2, 2));
}

#[test]
fn a_text_field_keeps_a_key_a_hand_edited_file_gave_to_a_command() {
    let (saved, typed) = match ShortcutPlatform::CURRENT {
        ShortcutPlatform::Linux => ("ctrl+left", "ctrl-left"),
        ShortcutPlatform::Mac => ("alt+left", "alt-left"),
    };
    let mut opened = opened(|store| {
        open_terminal(store);
        changed(store, ShortcutCommand::NewTab, saved);
    });
    opened.focus_sidebar_filter();
    opened.cx.simulate_input("demo");
    opened.press(typed);
    opened.cx.simulate_input("my ");
    assert_eq!(opened.tab_and_pane_counts(), (1, 1));
    opened.press("secondary-a secondary-c");
    let copied = opened.cx.read_from_clipboard().unwrap().text();
    assert_eq!(copied.as_deref(), Some("my demo"));
}

#[test]
fn the_switcher_lists_no_command_whose_menu_item_is_greyed() {
    let without_tabs =
        opened(|store| store.set_opens_terminal_on_select(false)).switcher_commands();
    let with_a_tab = opened(open_terminal).switcher_commands();
    let split = "Split Right".to_owned();
    assert!(with_a_tab.contains(&split));
    assert!(!without_tabs.contains(&split));
    assert!(without_tabs.contains(&"New Tab".to_owned()));
}

#[test]
fn the_switcher_lists_one_of_two_items_whose_titles_differ_by_an_ellipsis_alone() {
    let item = |title: &str, can_act| ListedMenuItem {
        path: path(&["Terminal", "Actions", title]),
        command: MenuCommand::Settings,
        shortcut: None,
        can_act,
        is_checked: false,
        is_in_app_menu: false,
    };

    let listed = choosable_items(vec![
        item("Build…", true),
        item("Build", true),
        item("Test", false),
        item("Test…", true),
    ]);

    assert_eq!(paths(&listed), ["Terminal > Actions > Build…"]);
}

#[test]
fn about_tells_the_version_in_the_window_in_front() {
    let mut opened = opened(open_terminal);
    opened.cx.dispatch_action(RunMenuCommand {
        command: MenuCommand::About,
    });
    opened.cx.run_until_parked();
    let (title, message) = opened.cx.pending_prompt().unwrap();
    assert_eq!(title, "Multishell");
    assert!(message.starts_with("Version "), "{message}");
}

#[test]
fn undo_and_redo_act_where_the_field_with_the_keyboard_has_a_step_to_take() {
    let mut opened = opened(open_terminal);
    let acting = |opened: &mut Opened| {
        opened.cx.run_until_parked();
        let items = opened.cx.update(|_, cx| {
            let (listed, landed) = std::sync::mpsc::channel();
            cx.defer(move |cx| listed.send(menu_items_now(cx)).unwrap());
            landed
        });
        opened.cx.run_until_parked();
        let items = items.recv().unwrap();
        ["Undo", "Redo"].map(|title| {
            menu_item_at(&path(&["Edit", title]), &items)
                .unwrap()
                .can_act
        })
    };
    let choose = |opened: &mut Opened, command| {
        opened
            .cx
            .update(|_, cx| cx.defer(move |cx| perform(MenuCommand::Shortcut(command), cx)));
    };
    assert_eq!(acting(&mut opened), [false, false]);

    opened.focus_sidebar_filter();
    assert_eq!(acting(&mut opened), [false, false]);
    opened.cx.simulate_input("demo");
    assert_eq!(acting(&mut opened), [true, false]);

    choose(&mut opened, ShortcutCommand::Undo);
    assert_eq!(acting(&mut opened), [false, true]);
    choose(&mut opened, ShortcutCommand::Redo);
    assert_eq!(acting(&mut opened), [true, false]);

    opened.press("cmd-t");
    assert_eq!(acting(&mut opened), [false, false]);
}
