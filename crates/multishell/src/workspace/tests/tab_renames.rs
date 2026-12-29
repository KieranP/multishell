use gpui::{Modifiers, MouseButton};
use multishell_core::model::tabs::TerminalTab;

use super::keyed::Keyed;
use super::*;

impl Keyed {
    fn names(&mut self) -> Vec<Option<String>> {
        self.saved(|workspace| {
            let tabs = workspace.tabs.iter();
            tabs.map(|tab| tab.custom_title.clone()).collect()
        })
    }

    fn right_click_beside_the_name(&mut self, tab: &'static str) {
        let bounds = self.cx.debug_bounds(tab).unwrap();
        let at = gpui::point(bounds.left() + px(3.0), bounds.center().y);
        let button = MouseButton::Right;
        self.cx.simulate_mouse_down(at, button, Modifiers::none());
        self.cx.simulate_mouse_up(at, button, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn is_renaming(&mut self) -> bool {
        let renaming = self.window.read_with(&self.cx, |workspace, cx| {
            let mut areas = workspace.tab_areas();
            areas.any(|(_, area)| area.read(cx).is_renaming_a_tab())
        });
        renaming.unwrap()
    }
}

fn named(names: &[&str]) -> Vec<Option<String>> {
    names.iter().map(|name| Some((*name).to_owned())).collect()
}

#[test]
fn a_name_thrown_away_by_escape_stays_thrown_away_as_the_keyboard_moves_on() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    keyed.begin_renaming("tab Two");
    keyed.cx.simulate_input("Scratch");

    keyed.cx.simulate_keystrokes("escape");
    keyed.type_in_the_filter();

    assert_eq!(keyed.names(), named(&["One", "Two"]));
    assert!(!keyed.is_renaming());
}

#[test]
fn renaming_a_second_tab_saves_the_first_ones_name_and_leaves_the_second_field_open() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    keyed.begin_renaming("tab Two");
    keyed.cx.simulate_input("Server");

    keyed.begin_renaming("tab One");
    assert!(keyed.is_renaming());
    keyed.cx.simulate_input("Build");
    keyed.cx.simulate_keystrokes("enter");

    assert_eq!(keyed.names(), named(&["Build", "Server"]));
    assert!(!keyed.is_renaming());
}

#[test]
fn a_right_click_on_an_open_name_field_opens_its_own_menu_and_not_the_tabs() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.begin_renaming("tab One");
    keyed.cx.simulate_input("Scratch");

    keyed.click_with(MouseButton::Right, "tab One");
    assert_eq!(keyed.cx.debug_bounds("context-menu-item 3"), None);
    keyed.click("context-menu-item 0");
    assert!(keyed.is_renaming());
    let cut = keyed.cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(cut.as_deref(), Some("Scratch"));
    keyed.cx.simulate_input("Server");
    keyed.cx.simulate_keystrokes("enter");

    assert_eq!(keyed.names(), named(&["Server"]));
}

#[test]
fn use_shell_title_with_the_name_field_open_is_not_undone_as_the_field_goes() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.begin_renaming("tab One");
    keyed.cx.simulate_input("Scratch");

    keyed.right_click_beside_the_name("tab One");
    keyed.click("context-menu-item 1");
    assert!(!keyed.is_renaming());
    keyed.type_in_the_filter();

    assert_eq!(keyed.names(), [None]);
}

#[test]
fn use_shell_title_chosen_by_the_keyboard_with_the_name_field_open_is_not_undone_either() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    keyed.begin_renaming("tab One");
    keyed.cx.simulate_input("Scratch");

    keyed.right_click_beside_the_name("tab One");
    keyed.cx.simulate_keystrokes("down down enter");
    keyed.cx.run_until_parked();
    assert_eq!(keyed.cx.debug_bounds("context-menu-item 1"), None);
    assert!(!keyed.is_renaming());
    keyed.type_in_the_filter();

    assert_eq!(keyed.names(), [None]);
}

#[test]
fn a_tab_gone_while_it_is_renamed_takes_its_field_and_gives_the_tab_left_the_keyboard() {
    type Going = fn(&mut WorkspaceStore, &TerminalTab);
    let ways: [(&str, Going); 2] = [
        ("closed", |store, tab| store.close_tab(tab.id)),
        ("its shell exited", |store, tab| {
            store.close_session(tab.focused_session_id);
        }),
    ];
    for (way, go) in ways {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
        keyed.begin_renaming("tab Two");
        let renamed = keyed.tab();

        keyed
            .cx
            .update(|_, cx| change(cx, |store| go(store, &renamed)));
        keyed.cx.run_until_parked();

        assert!(!keyed.is_renaming(), "{way}");
        assert!(keyed.has_keyboard_in_focused_pane(), "{way}");
        assert_eq!(keyed.names(), named(&["One"]), "{way}");
    }
}

#[test]
fn a_double_click_on_a_file_tab_shows_it_and_opens_no_name_field() {
    let mut keyed = Keyed::over(|store| {
        let repository = &WorktreeId::new(REPOSITORY);
        store.open_file_tab("src/main.rs", repository).unwrap();
        store.open_tab(repository, None, None).unwrap();
    });
    let at = keyed.center("tab main.rs");

    double_click(at, &mut keyed.cx);
    keyed.cx.run_until_parked();

    assert!(!keyed.is_renaming());
    let shown = keyed.saved(|workspace| {
        let worktree = WorktreeId::new(REPOSITORY);
        let group = workspace.focused_group(&worktree).unwrap();
        group.shown_tab_id == Some(workspace.file_tabs[0].id)
    });
    assert!(shown);
}

#[test]
fn a_middle_click_on_a_tab_behind_closes_it_and_leaves_the_shown_one_in_front() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);

    keyed.click_with(MouseButton::Middle, "tab One");

    assert_eq!(keyed.names(), named(&["Two", "Three"]));
    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("Three"));
    assert!(keyed.has_keyboard_in_focused_pane());
}
