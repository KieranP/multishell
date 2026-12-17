use gpui::{Capslock, KeyDownEvent, KeyUpEvent, Keystroke, ModifiersChangedEvent};

use libghostty_vt::mouse::Button;

use super::mouse_settings::configure;
use super::*;

const REPORT_ALL_KEYS: &str = "\x1b[>31u";
const REPORT_FOCUS: &str = "\x1b[?1004h";

pub(super) struct ListeningProgram {
    pub(super) pane: PointedPane,
    session: DaemonSession,
}

impl ListeningProgram {
    pub(super) fn printing(output: &str) -> ListeningProgram {
        let mut pane = PointedPane::printing("");
        let session = DaemonSession::opened_in(&mut pane.pane);
        pane.focus();
        pane.print(output);
        ListeningProgram { pane, session }
    }

    fn key_down(&mut self, key: &'static str, is_held: bool) {
        self.pane.visual.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held,
            prefer_character_input: false,
        });
    }

    fn key_up(&mut self, key: &'static str) {
        self.pane.visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
    }

    fn extra_button(&mut self, is_down: bool) {
        self.pane
            .pane
            .window
            .update(&mut self.pane.pane.cx, |pane, window, cx| {
                pane.extra_button(Button::Six, is_down, window, cx);
            })
            .unwrap();
    }

    fn hold(&mut self, modifiers: Modifiers) {
        self.pane.visual.simulate_modifiers_change(modifiers);
    }

    pub(super) fn heard(&mut self) -> String {
        self.pane
            .pane
            .window
            .update(&mut self.pane.pane.cx, |pane, _, _| {
                pane.send(b"the end".to_vec());
            })
            .unwrap();
        let echoed = self.session.echoed_through("the end");
        let typed = echoed.replace("\r\n", "").replace("^[", "ESC");
        without_drawing(&typed)
    }
}

fn without_drawing(output: &str) -> String {
    let mut pieces = output.split('\u{1b}');
    let first = pieces.next().unwrap_or_default().to_owned();
    pieces.fold(first, |typed, piece| {
        let end = piece
            .char_indices()
            .skip(1)
            .find(|(_, character)| ('@'..='~').contains(character))
            .map_or(piece.len(), |(index, _)| index + 1);
        typed + &piece[end..]
    })
}

#[test]
fn a_program_that_asks_for_key_releases_hears_each_once() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.pane.visual.simulate_keystrokes("a");
    program.key_up("a");
    program.key_up("a");

    let heard = program.heard();
    assert!(heard.contains("ESC[97;;97uESC[97;1:3u"), "{heard}");
    assert_eq!(heard.matches(":3u").count(), 1, "{heard}");
}

#[test]
fn a_held_arrow_is_heard_as_a_repeat() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.key_down("up", false);
    program.key_down("up", true);
    program.key_up("up");

    let heard = program.heard();
    assert!(heard.contains("ESC[1;1:1AESC[1;1:2AESC[1;1:3A"), "{heard}");
}

#[test]
fn a_release_is_heard_even_when_shift_went_up_first() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.pane.visual.simulate_keystrokes("!");
    program.key_up("1");

    let heard = program.heard();
    assert_eq!(heard.matches(":3u").count(), 1, "{heard}");
}

#[test]
fn a_program_that_did_not_ask_hears_no_release_or_lone_modifier() {
    let mut program = ListeningProgram::printing("");

    program.hold(Modifiers::shift());
    program.pane.visual.simulate_keystrokes("shift-a");
    program.key_up("shift-a");
    program.hold(Modifiers::none());

    let heard = program.heard();
    assert!(heard.contains("Athe end"), "{heard}");
    assert!(!heard.contains("ESC"), "{heard}");
}

#[test]
fn a_lone_modifier_is_heard_going_down_and_up() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.hold(Modifiers::shift());
    program.hold(Modifiers::none());

    let heard = program.heard();
    assert!(heard.contains("ESC[57441;2uESC[57441;1:3u"), "{heard}");
}

#[test]
fn caps_lock_is_heard_turning_on_and_off_and_marks_the_keys_between() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    let caps_lock = |on| ModifiersChangedEvent {
        modifiers: Modifiers::none(),
        capslock: Capslock { on },
    };

    program.pane.visual.simulate_event(caps_lock(true));
    program.key_down("up", false);
    program.key_up("up");
    program.pane.visual.simulate_event(caps_lock(false));

    let heard = program.heard();
    let expected = "ESC[57358;65uESC[1;65:1AESC[1;65:3AESC[57358;1:3u";
    assert!(heard.contains(expected), "{heard}");
}

#[test]
fn a_key_pressed_with_command_is_released_as_command_goes_up() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.hold(Modifiers::command());
    program.key_down("cmd-y", false);
    program.hold(Modifiers::none());

    let heard = program.heard();
    let released = heard.find("ESC[121;1:3u");
    let command_up = heard.find("ESC[57444;1:3u");
    assert!(released.is_some() && released < command_up, "{heard}");
}

#[test]
fn a_key_let_go_while_command_is_held_is_heard_going_up_then_and_only_once() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.hold(Modifiers::command());
    program.key_down("cmd-y", false);
    program.key_up("cmd-y");
    program.hold(Modifiers::none());

    let heard = program.heard();
    assert_eq!(heard.matches("ESC[121;").count(), 2, "{heard}");
    assert!(heard.contains("ESC[121;9:3u"), "{heard}");
}

#[test]
fn a_button_past_forward_is_heard_by_the_pane_the_pointer_is_over_until_it_goes_up() {
    let mut program = ListeningProgram::printing("\x1b[?1000h\x1b[?1006h");

    program.extra_button(true);
    program.extra_button(false);
    program.pane.hover(1, Modifiers::none());
    program.extra_button(true);
    program.extra_button(true);
    program.extra_button(false);

    let heard = program.heard();
    let reports = heard.matches("ESC[<66;").count();
    assert_eq!(reports, 2, "{heard}");
}

#[test]
fn a_key_a_keybind_took_is_not_heard_going_up() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    program
        .pane
        .pane
        .window
        .update(&mut program.pane.pane.cx, |pane, _, _| {
            pane.settings.keybinds.apply("f5=ignore").unwrap();
        })
        .unwrap();

    program.key_down("f5", false);
    program.key_up("f5");

    let heard = program.heard();
    assert!(!heard.contains("ESC"), "{heard}");
}

#[test]
fn keys_still_down_are_let_go_as_the_pane_loses_the_keyboard() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.hold(Modifiers::control());
    program.key_down("ctrl-up", false);
    program.pane.visual.deactivate_window();

    let heard = program.heard();
    assert!(heard.contains("ESC[1;5:3AESC[57442;1:3u"), "{heard}");
}

#[test]
fn letting_a_key_go_keeps_the_selection() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    program.key_down("up", false);
    program.pane.print("some text");
    program.pane.pane.press(KeybindAction::SelectAll);

    program.key_up("up");
    program.hold(Modifiers::shift());

    let selected = program
        .pane
        .pane
        .window
        .update(&mut program.pane.pane.cx, |pane, _, _| {
            pane.screen.as_ref().unwrap().selected_text()
        })
        .unwrap();
    assert_eq!(selected.as_deref(), Some("some text"));
}

#[test]
fn the_copy_keys_copy_a_selection_and_reach_the_program_with_none() {
    let (copy_keys, as_heard) = match cfg!(target_os = "macos") {
        true => ("cmd-c", "ESC[99;9u"),
        false => ("ctrl-shift-c", "ESC[99;6u"),
    };
    let mut program = ListeningProgram::printing("\x1b[>1usome text");
    let can_copy = |program: &mut ListeningProgram| {
        let visual = &mut program.pane.visual;
        visual.update(|window, cx| window.is_action_available(&text_field::Copy, cx))
    };
    assert!(!can_copy(&mut program));
    program.pane.visual.simulate_keystrokes(copy_keys);
    assert_eq!(program.pane.visual.read_from_clipboard(), None);

    program.pane.pane.press(KeybindAction::SelectAll);
    assert!(can_copy(&mut program));
    program.pane.visual.simulate_keystrokes(copy_keys);
    let copied = program.pane.visual.read_from_clipboard().unwrap().text();
    assert_eq!(copied.as_deref(), Some("some text"));

    let heard = program.heard();
    assert_eq!(heard.matches(as_heard).count(), 1, "{heard}");
}

#[test]
fn a_program_that_asks_hears_the_pane_lose_the_keyboard_and_get_it_back() {
    let mut program = ListeningProgram::printing(REPORT_FOCUS);

    program.pane.visual.deactivate_window();
    program.pane.focus();

    let heard = program.heard();
    assert!(heard.contains("ESC[IESC[OESC[Ithe end"), "{heard}");
}

#[test]
fn a_program_that_did_not_ask_hears_nothing_of_the_keyboard() {
    let mut program = ListeningProgram::printing("");

    program.pane.visual.deactivate_window();
    program.pane.focus();

    let heard = program.heard();
    assert!(!heard.contains("ESC"), "{heard}");
}

#[test]
fn a_program_asking_again_without_turning_focus_reports_off_is_told_once() {
    let mut program = ListeningProgram::printing(REPORT_FOCUS);

    program.pane.print(REPORT_FOCUS);

    let heard = program.heard();
    assert_eq!(heard.matches("ESC[I").count(), 1, "{heard}");
}

#[test]
fn a_key_from_the_helper_goes_up_again_with_its_modifiers_around_it() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    let key = multishell_daemon::control::ControlKey::parse("ctrl-up").unwrap();

    program
        .pane
        .pane
        .window
        .update(&mut program.pane.pane.cx, |pane, window, cx| {
            pane.press_from_helper(&[key], window, cx)
        })
        .unwrap();

    let heard = program.heard();
    let expected = "ESC[57442;5uESC[1;5:1AESC[1;5:3AESC[57442;1:3u";
    assert!(heard.contains(expected), "{heard}");
}

#[test]
fn a_program_stops_the_keyboard_only_where_the_ghostty_file_lets_it() {
    let heard_typing = |is_allowed: bool| {
        let mut program = ListeningProgram::printing("");
        configure(&mut program.pane, |settings| {
            settings.programs_may_lock_keyboard = is_allowed;
        });
        program.pane.print("\x1b[2h");
        program.pane.visual.simulate_keystrokes("a");
        program.pane.visual.simulate_input("b");
        program.pane.print("\x1b[2l");
        program.pane.visual.simulate_keystrokes("c");
        program.heard()
    };

    let refused = heard_typing(false);
    let allowed = heard_typing(true);

    assert!(refused.contains("abcthe end"), "{refused}");
    assert!(
        allowed.contains("cthe end") && !allowed.contains("ab"),
        "{allowed}"
    );
}

#[test]
fn a_program_hears_a_remapped_modifier_as_the_one_it_is_taken_for() {
    let mut program = ListeningProgram::printing("\x1b[>1u");
    configure(&mut program.pane, |settings| {
        settings.key_remaps.apply("ctrl=alt").unwrap();
    });

    program.key_down("ctrl-x", false);

    let heard = program.heard();
    assert!(heard.starts_with("ESC[120;3u"), "{heard}");
}
