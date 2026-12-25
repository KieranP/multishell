use multishell_platform::hold_control_click_for_test;
use multishell_terminal::config::RightClickAction;

use super::mouse_settings::{configure, selected};
use super::program_keys::ListeningProgram;
use super::*;

fn as_gpui_has_it(pane: &mut PointedPane, column: u16, is_down: bool) {
    let position = pane.cell(column);
    hold_control_click_for_test(true);
    let button = MouseButton::Right;
    match is_down {
        true => pane
            .visual
            .simulate_mouse_down(position, button, Modifiers::none()),
        false => pane
            .visual
            .simulate_mouse_up(position, button, Modifiers::none()),
    }
    hold_control_click_for_test(false);
}

#[test]
fn a_program_hears_a_control_click_as_the_left_button_with_control() {
    let mut program = ListeningProgram::printing("\x1b[?1000h\x1b[?1006h");

    as_gpui_has_it(&mut program.pane, 1, true);
    as_gpui_has_it(&mut program.pane, 1, false);

    let heard = program.heard();
    assert!(heard.starts_with("ESC[<16;2;1MESC[<16;2;1m"), "{heard}");
}

#[test]
fn a_control_click_selects_as_a_left_click_and_does_what_no_right_click_would() {
    let mut pane = PointedPane::printing("first second");
    configure(&mut pane, |settings| {
        settings.right_click_action = RightClickAction::ContextMenu;
    });

    as_gpui_has_it(&mut pane, 1, true);
    assert_eq!(selected(&mut pane), None);
    let end = pane.cell(4);
    pane.visual
        .simulate_mouse_move(end, MouseButton::Left, Modifiers::control());
    as_gpui_has_it(&mut pane, 4, false);

    assert_eq!(selected(&mut pane).as_deref(), Some("irs"));
}

#[test]
fn a_left_press_ends_as_the_button_goes_up_with_control_pressed_since() {
    let mut pane = PointedPane::printing("first second");
    let holds_a_button = |pane: &mut PointedPane| {
        let held = |pane: &mut TerminalPane, _: &mut Window, _: &mut Context<TerminalPane>| {
            pane.holds_a_button_for_test()
        };
        pane.pane.window.update(&mut pane.pane.cx, held).unwrap()
    };

    pane.press(1, Modifiers::none());
    assert!(holds_a_button(&mut pane));
    as_gpui_has_it(&mut pane, 1, false);

    assert!(!holds_a_button(&mut pane));
}

fn heard_of_a_shift_click(output: &str) -> String {
    let mut program = ListeningProgram::printing(output);
    program.pane.press(1, Modifiers::shift());
    program.pane.release(1, Modifiers::shift());
    program.heard()
}

#[test]
fn a_program_that_asks_for_shift_clicks_hears_them_until_it_gives_them_up() {
    let asks = "\x1b[?1000h\x1b[?1006h\x1b[>1s";
    let heard = heard_of_a_shift_click(asks);
    assert!(heard.starts_with("ESC[<4;2;1MESC[<4;2;1m"), "{heard}");

    let heard = heard_of_a_shift_click(&format!("{asks}\x1b[>0s"));
    assert!(heard.starts_with("the end"), "{heard}");
}
