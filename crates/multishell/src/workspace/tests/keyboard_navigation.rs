//! The sheets and the main window from the keyboard alone, with the Mac's
//! keyboard navigation on and off.

use multishell_core::model::settings::ShortcutCommand;
use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::components::keyboard_control::keys_for_test::{
    MORE_TABS_THAN_STOPS, is_in_a_text_field, is_ringed, press, press_and_let_go, reached_by,
    tab_to,
};
use multishell_ui::components::tab_stepping;
use multishell_ui::nodes_for_test::focused_label;

use super::keyed::Keyed;
use super::*;
use crate::files_panel::PANEL_TOGGLE_SELECTOR;
use crate::words::t;

impl Keyed {
    fn over_a_shell_with_the_filter_open() -> Keyed {
        let mut keyed = Keyed::over_named_tabs(&["One"]);
        keyed.type_in_the_filter();
        keyed
    }

    fn open_new_worktree(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let project = Some(ProjectId::new(REPOSITORY));
                workspace.open_new_worktree_sheet(project, window, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn open_remote_project(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.open_remote_project_sheet(window, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    pub(super) fn has_sheet(&mut self) -> bool {
        let has_sheet = |workspace: &Workspace, _: &App| workspace.sheet.is_some();
        self.window.read_with(&self.cx, has_sheet).unwrap()
    }

    fn shows_files_panel(&mut self) -> bool {
        self.cx.update(|_, cx| is_files_panel_on_screen(cx))
    }
}

#[test]
fn tab_goes_round_the_new_worktree_sheet_in_reading_order_and_shift_tab_back() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();
    keyed.open_new_worktree();
    let round = [
        t!("sheet-based-on"),
        t!("action-cancel"),
        t!("sheet-project"),
        t!("sheet-new-branch"),
        t!("sheet-existing-branch"),
        t!("sheet-branch"),
    ];

    let reached = reached_by("tab", 2 * round.len(), &mut keyed.cx);
    assert_eq!(reached, [round.clone(), round.clone()].concat());

    let mut back = round.to_vec();
    back.reverse();
    back.rotate_left(1);
    assert_eq!(reached_by("shift-tab", back.len(), &mut keyed.cx), back);
}

#[test]
fn space_presses_a_sheets_cancel_which_is_ringed() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_tabs(1);
    keyed.open_new_worktree();
    tab_to(&t!("action-cancel"), &mut keyed.cx);
    assert!(is_ringed(&mut keyed.cx));

    press_and_let_go("space", &mut keyed.cx);

    assert!(!keyed.has_sheet());
    assert!(keyed.has_keyboard_in_focused_pane());
}

#[test]
fn return_on_a_sheets_cancel_does_nothing_while_its_default_button_is_greyed() {
    turn_keyboard_navigation_on_for_test();
    for opens in [Keyed::open_new_worktree, Keyed::open_remote_project] {
        let mut keyed = Keyed::over_tabs(1);
        opens(&mut keyed);
        tab_to(&t!("action-cancel"), &mut keyed.cx);

        press_and_let_go("enter", &mut keyed.cx);

        assert!(keyed.has_sheet());
        assert_eq!(focused_label(&mut keyed.cx), Some(t!("action-cancel")));
    }
}

#[test]
fn tab_reaches_a_remote_projects_add_once_it_can_be_pressed() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();
    keyed.open_remote_project();
    let (host, path) = (t!("sheet-host"), t!("sheet-path"));
    let (cancel, add) = (t!("action-cancel"), t!("sheet-add-project"));

    let reached = reached_by("tab", 3, &mut keyed.cx);
    assert_eq!(reached, [path, cancel.clone(), host.clone()]);
    keyed.cx.simulate_input("build-box");
    press("tab", &mut keyed.cx);
    keyed.cx.simulate_input("/srv/widgets");
    let reached = reached_by("tab", 3, &mut keyed.cx);
    assert_eq!(reached, [cancel, add, host]);
}

#[test]
fn escape_closes_the_remote_project_sheet_from_its_cancel_button() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_tabs(1);
    keyed.open_remote_project();
    tab_to(&t!("action-cancel"), &mut keyed.cx);

    press("escape", &mut keyed.cx);

    assert!(!keyed.has_sheet());
}

#[test]
fn a_click_on_a_sheets_pop_up_leaves_the_keyboard_in_the_field() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_tabs(1);
    keyed.open_new_worktree();

    keyed.click("sheet-pop-up BaseBranch");
    keyed.click("sheet-pop-up BaseBranch");

    assert_eq!(focused_label(&mut keyed.cx), Some(t!("sheet-branch")));
}

#[test]
fn tab_in_a_sheet_and_in_the_window_stops_at_fields_alone_with_keyboard_navigation_off() {
    for opens_sheet in [true, false] {
        let mut keyed = Keyed::over_a_shell_with_the_filter_open();
        if opens_sheet {
            keyed.open_new_worktree();
        }
        for key in ["tab", "shift-tab"] {
            for _ in 0..MORE_TABS_THAN_STOPS / 8 {
                press(key, &mut keyed.cx);
                assert!(is_in_a_text_field(&mut keyed.cx));
                assert!(!is_ringed(&mut keyed.cx));
            }
        }
    }
}

#[test]
fn tab_goes_on_from_the_filter_to_the_windows_buttons_and_never_into_a_pane() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();

    let mut reached = Vec::new();
    for _ in 0..MORE_TABS_THAN_STOPS {
        press("tab", &mut keyed.cx);
        assert!(!keyed.has_keyboard_in_focused_pane());
        assert!(is_ringed(&mut keyed.cx) || is_in_a_text_field(&mut keyed.cx));
        reached.push(focused_label(&mut keyed.cx).unwrap_or_default());
    }

    for button in [
        t!("sidebar-new-remote-project"),
        t!("sidebar-sort-worktrees"),
        t!("sidebar-new-worktree"),
        t!("action-worktree-actions"),
        t!("files-panel-toggle"),
        t!("tab-new"),
    ] {
        assert!(reached.contains(&button), "{button} in {reached:?}");
    }
    let is_a_tab_reached = reached.iter().any(|it| it.starts_with("One"));
    assert!(!is_a_tab_reached, "{reached:?}");
}

#[test]
fn tab_in_a_pane_is_the_programs_with_keyboard_navigation_on() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_tabs(1);

    for key in ["tab", "shift-tab", "enter", "space"] {
        press_and_let_go(key, &mut keyed.cx);

        assert!(keyed.has_keyboard_in_focused_pane(), "{key}");
        let is_bound = keyed.cx.update(|window, _| {
            let context = window.context_stack();
            context
                .iter()
                .any(|it| it.contains(tab_stepping::KEY_CONTEXT))
        });
        assert!(!is_bound, "{key}");
    }
}

#[test]
fn tab_goes_on_past_the_files_panels_button_that_its_own_press_takes_away() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();
    if keyed.shows_files_panel() {
        keyed.click(PANEL_TOGGLE_SELECTOR);
    }
    tab_to(&t!("files-panel-toggle"), &mut keyed.cx);
    press("tab", &mut keyed.cx);
    let next = focused_label(&mut keyed.cx);
    press("shift-tab", &mut keyed.cx);

    press_and_let_go("space", &mut keyed.cx);
    assert!(keyed.shows_files_panel());
    press("tab", &mut keyed.cx);

    assert_eq!(focused_label(&mut keyed.cx), next);
}

#[test]
fn shift_tab_goes_back_from_where_a_button_that_went_was() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();
    if keyed.shows_files_panel() {
        keyed.click(PANEL_TOGGLE_SELECTOR);
    }
    tab_to(&t!("files-panel-toggle"), &mut keyed.cx);
    press_and_let_go("space", &mut keyed.cx);

    press("shift-tab", &mut keyed.cx);

    let before = Some(t!("action-worktree-actions"));
    assert_eq!(focused_label(&mut keyed.cx), before);
}

#[test]
fn a_click_on_a_button_leaves_the_keyboard_in_the_filter() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();

    keyed.click(PANEL_TOGGLE_SELECTOR);
    keyed.cx.simulate_input("demo");

    assert_eq!(keyed.filter_text(), "demo");
}

#[test]
fn a_tab_opened_once_the_button_with_the_keyboard_has_gone_takes_it() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_a_shell_with_the_filter_open();
    if keyed.shows_files_panel() {
        keyed.click(PANEL_TOGGLE_SELECTOR);
    }
    tab_to(&t!("files-panel-toggle"), &mut keyed.cx);
    press_and_let_go("space", &mut keyed.cx);

    keyed.run(ShortcutCommand::NewTab);

    assert!(keyed.has_keyboard_in_focused_pane());
}

#[test]
fn space_flips_the_boards_switch_and_the_board_keeps_the_keyboard_after_a_click_on_it() {
    turn_keyboard_navigation_on_for_test();
    let mut keyed = Keyed::over_tabs(1);
    keyed.cx.update(|_, cx| agents::toggle_board(cx));
    keyed.cx.run_until_parked();
    let shows_all = |keyed: &mut Keyed| keyed.saved(|it| it.shows_all_terminals);
    let before = shows_all(&mut keyed);

    tab_to(&t!("board-show-all-terminals"), &mut keyed.cx);
    press_and_let_go("space", &mut keyed.cx);
    assert_eq!(shows_all(&mut keyed), !before);

    keyed.click("show-all-terminals");
    assert_eq!(shows_all(&mut keyed), before);
    assert!(!is_ringed(&mut keyed.cx));
    let has_keyboard = keyed.window.update(&mut keyed.cx, |workspace, window, cx| {
        let board = workspace.board.read(cx);
        board.focus_handle(cx).is_focused(window)
    });
    assert!(has_keyboard.unwrap());
}
