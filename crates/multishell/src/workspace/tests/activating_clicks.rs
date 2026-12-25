use gpui::{Modifiers, MouseButton, VisualTestContext};
use multishell_ui::components::context_menu::has_open_menu;

use super::window_keybinds::Keyed;
use super::*;

fn press_from_behind(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.deactivate_window();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: true,
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn click_from_behind(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    press_from_behind(at, cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn a_click_that_brings_the_window_forward_presses_nothing_it_lands_on() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let before = keyed.strip();

    for selector in ["close-tab", "tab One"] {
        let at = keyed.center(selector);
        click_from_behind(at, &mut keyed.cx);
    }

    assert_eq!(keyed.strip(), before);
    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("Two"));
    keyed.click("tab One");
    assert_eq!(keyed.name_of_active_tab().as_deref(), Some("One"));
}

#[test]
fn a_click_that_brings_the_window_forward_gives_the_pane_under_it_the_keyboard_and_no_more() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    let panes = keyed.tab().root.session_ids();
    let first = keyed.pane_bounds()[0].center();
    assert_eq!(keyed.focused(), 1);

    press_from_behind(first, &mut keyed.cx);

    assert_eq!(keyed.focused(), 0);
    assert!(keyed.has_keyboard_in_focused_pane());
    let is_pressed = keyed.window.read_with(&keyed.cx, |workspace, cx| {
        let pane = workspace.panes().read(cx).pane(panes[0]).unwrap();
        pane.read(cx).holds_a_button_for_test()
    });
    assert!(!is_pressed.unwrap());
}

#[test]
fn a_click_that_brings_the_window_forward_leaves_the_keyboard_where_a_sheet_covers_the_pane() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    let first = keyed.pane_bounds()[0].center();
    keyed.open_switcher();

    press_from_behind(first, &mut keyed.cx);

    assert_eq!(keyed.focused(), 1);
    assert!(keyed.switcher_text().is_some());
}

#[test]
fn a_click_that_brings_settings_forward_opens_no_menu() {
    let mut keyed = Keyed::over_tabs(1);
    let mut settings = keyed.turn_to_settings();
    let menu = settings.debug_bounds("settings-scope").unwrap().center();

    click_from_behind(menu, &mut settings);
    assert!(!settings.update(|window, cx| has_open_menu(window, cx)));

    settings.simulate_click(menu, Modifiers::none());
    settings.run_until_parked();
    assert!(settings.update(|window, cx| has_open_menu(window, cx)));
}
