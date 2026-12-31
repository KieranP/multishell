use gpui::{Modifiers, MouseButton};

use super::empty_worktrees::hear_agents;
use super::keyed::Keyed;
use super::*;
use crate::files_panel::toggle_pane;
use crate::test_support::drawn_elements::bounds_of;

impl Keyed {
    pub(super) fn over_named_tabs(names: &[&str]) -> Keyed {
        Keyed::over(|store| {
            for name in names {
                let tab = store
                    .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                    .unwrap();
                store.set_custom_title(tab.id, Some(name));
            }
        })
    }

    pub(super) fn over_two_groups() -> Keyed {
        Keyed::over(|store| {
            let repository = &WorktreeId::new(REPOSITORY);
            for name in ["One", "Two", "Right"] {
                let tab = store.open_tab(repository, None, None).unwrap();
                store.set_custom_title(tab.id, Some(name));
                if name == "Right" {
                    store.move_tab_to_new_group(tab.id, TabPlacement::After, tab.group_id);
                }
            }
        })
    }

    pub(super) fn groups(&mut self) -> Vec<String> {
        self.saved(|workspace| {
            let worktree = WorktreeId::new(REPOSITORY);
            let groups = workspace.groups_in(&worktree);
            groups.map(|group| group.id.to_string()).collect()
        })
    }

    pub(super) fn center(&mut self, selector: &str) -> gpui::Point<Pixels> {
        let bounds = bounds_of(selector, &mut self.cx);
        bounds.unwrap_or_else(|| panic!("{selector}")).center()
    }

    pub(super) fn click(&mut self, selector: &str) {
        let at = self.center(selector);
        self.cx.simulate_click(at, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn click_with(&mut self, button: MouseButton, selector: &str) {
        let at = self.center(selector);
        self.cx.simulate_mouse_down(at, button, Modifiers::none());
        self.cx.simulate_mouse_up(at, button, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn type_in_the_filter(&mut self) {
        self.focus_the_filter();
        assert!(!self.has_keyboard_in_focused_pane());
    }

    fn focus_the_filter(&mut self) {
        self.run(ShortcutCommand::FilterProjects);
    }

    pub(super) fn open_switcher(&mut self) {
        self.run(ShortcutCommand::QuickSwitcher);
        assert!(self.switcher_text().is_some());
    }

    pub(super) fn run(&mut self, command: ShortcutCommand) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.run_menu_command(command, window, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn show_page(&mut self, page: PanelPage) {
        self.cx.update(|_, cx| toggle_pane(page, cx));
        self.cx.run_until_parked();
    }

    pub(super) fn filter_text(&mut self) -> String {
        let text = self.window.read_with(&self.cx, |workspace, cx| {
            let sidebar = workspace.sidebar().read(cx);
            sidebar.filter_text_for_test().to_owned()
        });
        text.unwrap()
    }

    fn search_text(&mut self) -> String {
        let text = self.window.read_with(&self.cx, |workspace, cx| {
            let field = workspace.files_panel().read(cx).search_field_for_test();
            field.read(cx).text().to_owned()
        });
        text.unwrap()
    }

    pub(super) fn switcher_text(&mut self) -> Option<String> {
        let text = self.window.read_with(&self.cx, |workspace, cx| {
            let switcher = workspace.quick_switcher()?;
            Some(switcher.read(cx).text().to_owned())
        });
        text.unwrap()
    }

    pub(super) fn begin_renaming(&mut self, tab: &str) {
        let at = self.center(tab);
        double_click(at, &mut self.cx);
        self.cx.run_until_parked();
        assert!(!self.has_keyboard_in_focused_pane());
    }

    pub(super) fn name_of_active_tab(&mut self) -> Option<String> {
        self.tab().custom_title
    }
}

#[test]
fn a_click_on_the_tab_already_shown_keeps_the_keyboard_in_its_pane() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    assert!(keyed.has_keyboard_in_focused_pane());

    keyed.click("tab Two");

    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("Two"));
    assert!(keyed.has_keyboard_in_focused_pane());
}

#[test]
fn what_a_click_turns_to_opens_or_closes_takes_the_keyboard_from_the_sidebars_filter() {
    let acts: [(&str, &[&str]); 8] = [
        ("the shown tab", &["tab Right"]),
        ("a tab behind", &["tab One"]),
        ("a strip's empty end", &["strip-end LEFT"]),
        ("a new shell", &["new-tab LEFT", "context-menu-item 0"]),
        ("a split", &["split-right LEFT"]),
        ("a group already focused", &["strip-end RIGHT"]),
        ("a closed tab", &["close-tab"]),
        ("a split down", &["split-down RIGHT"]),
    ];
    for (act, clicks) in acts {
        let mut keyed = Keyed::over_two_groups();
        keyed.cx.simulate_resize(gpui::size(px(1600.0), px(800.0)));
        let groups = keyed.groups();
        keyed.type_in_the_filter();

        for click in clicks {
            let selector = click.replace("LEFT", &groups[0]);
            keyed.click(&selector.replace("RIGHT", &groups[1]));
        }

        assert!(keyed.has_keyboard_in_focused_pane(), "{act}");
    }
}

#[test]
fn a_middle_click_or_the_tab_menu_hands_the_keyboard_to_the_pane_it_ends_on() {
    let mut closing = Keyed::over_named_tabs(&["One", "Two"]);
    closing.type_in_the_filter();
    closing.click_with(MouseButton::Middle, "tab Two");
    assert_eq!(closing.strip().len(), 1);
    assert!(closing.has_keyboard_in_focused_pane());

    let mut moving = Keyed::over_named_tabs(&["One", "Two"]);
    moving.type_in_the_filter();
    moving.click_with(MouseButton::Right, "tab One");
    moving.click("context-menu-item 3");
    assert_eq!(moving.groups().len(), 2);
    assert_eq!(moving.name_of_active_tab().as_deref(), Some("One"));
    assert!(moving.has_keyboard_in_focused_pane());
}

#[test]
fn a_press_that_changes_no_tab_leaves_the_keyboard_in_the_pane_or_field_that_has_it() {
    let names: Vec<String> = (0..20).map(|number| format!("Tab {number}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut full = Keyed::over_named_tabs(&names);
    full.click("tab-strip-arrow Leading");
    assert!(full.has_keyboard_in_focused_pane());

    let mut split = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    split.click("pane-divider 1");
    assert!(split.has_keyboard_in_focused_pane());

    let mut keyed = Keyed::over_two_groups();
    for (button, target) in [
        (MouseButton::Left, "group-divider 1"),
        (MouseButton::Right, "tab One"),
    ] {
        keyed.click_with(button, target);
        assert!(keyed.has_keyboard_in_focused_pane(), "{target}");
    }
    keyed.type_in_the_filter();
    keyed.click("group-divider 1");
    keyed.cx.simulate_input("demo");
    assert_eq!(keyed.filter_text(), "demo");
}

#[test]
fn filter_projects_selects_the_text_of_a_field_already_open_unless_it_has_the_keyboard() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.type_in_the_filter();
    keyed.cx.simulate_input("dem");
    keyed.run(ShortcutCommand::FilterProjects);
    keyed.cx.simulate_input("o");
    assert_eq!(keyed.filter_text(), "demo");

    let group = keyed.groups()[0].clone();
    keyed.click(&format!("strip-end {group}"));
    keyed.type_in_the_filter();
    keyed.cx.simulate_input("main");
    assert_eq!(keyed.filter_text(), "main");
}

#[test]
fn the_search_shortcut_selects_the_text_the_search_field_kept() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.show_page(PanelPage::Search);
    keyed.cx.simulate_input("first");
    assert_eq!(keyed.search_text(), "first");
    keyed.show_page(PanelPage::Changes);

    keyed.show_page(PanelPage::Search);
    keyed.cx.simulate_input("second");

    assert_eq!(keyed.search_text(), "second");
}

#[test]
fn a_tabs_name_field_left_for_the_filter_is_saved_and_leaves_the_keyboard_there() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    keyed.begin_renaming("tab Two");
    keyed.cx.simulate_input("Server");

    keyed.type_in_the_filter();
    keyed.cx.simulate_input("demo");

    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("Server"));
    assert_eq!(keyed.filter_text(), "demo");
}

#[test]
fn a_tabs_name_field_ended_by_a_key_or_by_turning_to_another_app_gives_the_pane_the_keyboard() {
    for key in ["enter", "escape"] {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
        keyed.begin_renaming("tab Two");
        keyed.cx.simulate_keystrokes(key);
        assert!(keyed.has_keyboard_in_focused_pane(), "{key}");
    }

    let mut away = Keyed::over_named_tabs(&["One", "Two"]);
    away.begin_renaming("tab Two");
    away.cx.deactivate_window();
    away.cx.run_until_parked();
    away.cx.update(|window, _| window.activate_window());
    away.cx.run_until_parked();
    assert!(away.has_keyboard_in_focused_pane());
}

#[test]
fn the_switcher_stays_up_with_its_text_and_keyboard_while_another_app_is_in_front() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.open_switcher();
    keyed.cx.simulate_input("dem");

    keyed.cx.deactivate_window();
    keyed.cx.run_until_parked();
    assert!(keyed.switcher_text().is_some());
    keyed.cx.update(|window, _| window.activate_window());
    keyed.cx.run_until_parked();

    keyed.cx.simulate_input("o");
    assert_eq!(keyed.switcher_text().as_deref(), Some("demo"));
}

#[test]
fn the_switcher_closes_once_the_keyboard_is_elsewhere_in_its_window() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.open_switcher();
    keyed.type_in_the_filter();
    assert_eq!(keyed.switcher_text(), None);

    let mut away = Keyed::over_named_tabs(&["One"]);
    away.open_switcher();
    away.cx.deactivate_window();
    away.cx.run_until_parked();
    away.type_in_the_filter();
    away.cx.update(|window, _| window.activate_window());
    away.cx.run_until_parked();
    assert_eq!(away.switcher_text(), None);
}

#[test]
fn an_agent_button_with_no_tab_open_opens_nothing_where_the_worktrees_folder_went_missing() {
    let mut keyed = Keyed::over(|store| store.set_opens_terminal_on_select(false));
    keyed.cx.update(|_, cx| hear_agents(&["codex"], cx));
    keyed.cx.run_until_parked();
    keyed
        .cx
        .update(|_, cx| lose_folder_for_test(REPOSITORY, cx));

    keyed.click("new-agent-tab-codex");

    assert!(keyed.cx.has_pending_prompt());
    assert_eq!(keyed.saved(|workspace| workspace.sessions.len()), 0);
}

#[test]
fn a_tab_opened_from_the_screen_with_none_takes_the_keyboard_from_the_filter() {
    for button in ["new-shell-tab", "new-agent-tab-codex"] {
        let mut keyed = Keyed::over(|store| store.set_opens_terminal_on_select(false));
        keyed.cx.update(|_, cx| hear_agents(&["codex"], cx));
        keyed.cx.run_until_parked();
        keyed.focus_the_filter();

        keyed.click(button);

        assert!(keyed.has_keyboard_in_focused_pane(), "{button}");
    }
}
