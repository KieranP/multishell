use libghostty_vt::key::OptionAsAlt;

use multishell_platform::hold_native_key_for_test;

use super::mouse_settings::configure;
use super::program_keys::{ListeningProgram, REPORT_ALL_KEYS};
use super::*;

const B: u16 = 11;
const DIGIT_1: u16 = 18;
const MINUS: u16 = 27;
const LEFT_BRACKET: u16 = 33;
const I: u16 = 34;
const M: u16 = 46;
const KEYPAD_ENTER: u16 = 76;
const LEFT_ARROW: u16 = 123;
const UP_ARROW: u16 = 126;
const KEYPAD_1: u16 = 83;
const EISU: u16 = 102;
const KANA: u16 = 104;

fn control_shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::control()
    }
}

fn option_shift() -> Modifiers {
    Modifiers {
        alt: true,
        ..Modifiers::shift()
    }
}

impl ListeningProgram {
    fn mac_key(&mut self, code: u16, held: Modifiers, as_gpui_has_it: &'static str) {
        hold_native_key_for_test(Some((code, held)));
        self.pane.visual.simulate_keystrokes(as_gpui_has_it);
        self.key_up(as_gpui_has_it);
        hold_native_key_for_test(None);
    }
}

impl ListeningProgram {
    fn input_method_passes_on(&mut self, code: u16, held: Modifiers, text: &str) {
        hold_native_key_for_test(Some((code, held)));
        self.pane.commit(text);
        hold_native_key_for_test(None);
    }
}

fn heard_from(program: &mut ListeningProgram) -> String {
    let heard = program.heard();
    heard.replace("the end", "")
}

#[test]
fn a_plain_left_the_input_method_commits_on_leaves_the_caret_and_the_next_one_moves_it() {
    let shift = Modifiers::shift();
    for (code, held, key, heard) in [
        (LEFT_ARROW, Modifiers::none(), "left", "한ESC[D"),
        (LEFT_ARROW, shift, "shift-left", "한ESC[1;2DESC[1;2D"),
        (UP_ARROW, Modifiers::none(), "up", "한ESC[AESC[A"),
    ] {
        let mut program = ListeningProgram::printing("");
        program.pane.compose("한");
        hold_native_key_for_test(Some((code, held)));
        program.pane.commit("한");
        program.mac_key(code, held, key);
        program.mac_key(code, held, key);
        assert_eq!(heard_from(&mut program), heard, "{key}");
    }
}

#[test]
fn a_key_an_input_method_passes_on_as_typed_runs_its_keybind() {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        for keybind in ["1=text:one", "f5>shift+-=text:two"] {
            assert!(settings.keybinds.apply(keybind).is_some(), "{keybind}");
        }
    });

    program.input_method_passes_on(DIGIT_1, Modifiers::none(), "1");
    program.key_down("f5", false);
    program.input_method_passes_on(MINUS, Modifiers::shift(), "_");
    program.pane.compose("い");
    program.input_method_passes_on(DIGIT_1, Modifiers::none(), "1");
    program.input_method_passes_on(DIGIT_1, Modifiers::none(), "壱");

    assert_eq!(heard_from(&mut program), "onetwo1壱");
}

#[test]
fn a_key_an_input_method_passes_on_as_typed_is_heard_as_that_key() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    for _ in 0..2 {
        program.input_method_passes_on(DIGIT_1, Modifiers::none(), "1");
    }
    hold_native_key_for_test(Some((DIGIT_1, Modifiers::none())));
    program.key_up("1");
    hold_native_key_for_test(None);

    let expected = "ESC[49;;49uESC[49;1:2;49uESC[49;1:3u";
    assert_eq!(heard_from(&mut program), expected);
}

#[test]
fn a_key_that_switches_the_input_source_goes_to_macos_and_not_to_the_program() {
    for output in ["", REPORT_ALL_KEYS] {
        for code in [EISU, KANA] {
            let mut program = ListeningProgram::printing(output);
            hold_native_key_for_test(Some((code, Modifiers::none())));
            assert!(!program.keeps("\u{10}->\u{10}"), "{code}");
            program.pane.commit("\u{10}");
            program.key_up("\u{10}");
            hold_native_key_for_test(None);
            assert_eq!(heard_from(&mut program), "", "{code} {output:?}");
        }
    }
}

#[test]
fn control_with_any_key_reaches_the_program() {
    for (code, held, as_gpui_has_it, heard) in [
        (MINUS, control_shift(), "ctrl-_", "^_"),
        (B, control_shift(), "ctrl-shift-b", "ESC[98;6u"),
        (I, Modifiers::control(), "ctrl-i", "ESC[105;5u"),
        (M, Modifiers::control(), "ctrl-m", "ESC[109;5u"),
        (LEFT_BRACKET, Modifiers::control(), "ctrl-[", "ESC[91;5u"),
        (B, Modifiers::control(), "ctrl-b", "^B"),
    ] {
        let mut program = ListeningProgram::printing("");
        program.mac_key(code, held, as_gpui_has_it);
        assert_eq!(heard_from(&mut program), heard, "{as_gpui_has_it}");
    }
}

#[test]
fn a_program_that_asks_for_other_keys_modified_hears_control_as_a_modifier() {
    let mut program = ListeningProgram::printing("\x1b[>4;2m");
    program.mac_key(B, Modifiers::control(), "ctrl-b");
    assert_eq!(heard_from(&mut program), "ESC[27;5;98~");
}

#[test]
fn option_as_alt_keeps_shift_in_what_it_sends() {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        settings.option_as_alt = Some(OptionAsAlt::True);
    });
    program.mac_key(B, option_shift(), "alt-shift-b->ı");
    assert_eq!(heard_from(&mut program), "ESCB");
}

#[test]
fn option_that_types_accents_still_does() {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        settings.option_as_alt = Some(OptionAsAlt::False);
    });
    program.mac_key(B, Modifiers::alt(), "alt-b->∫");
    assert_eq!(heard_from(&mut program), "∫");
}

#[test]
fn a_keypad_key_is_told_from_the_main_one() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    program.mac_key(KEYPAD_1, Modifiers::none(), "1->1");
    program.mac_key(KEYPAD_ENTER, Modifiers::none(), "enter");
    let heard = heard_from(&mut program);
    let expected = "ESC[57400;;49uESC[57400::49;1:3uESC[57414uESC[57414;1:3u";
    assert_eq!(heard, expected);
}

#[test]
fn a_symbol_typed_with_shift_is_its_key_with_shift() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    program.mac_key(MINUS, Modifiers::shift(), "_->_");
    let heard = heard_from(&mut program);
    assert_eq!(heard, "ESC[45:95;2;95uESC[45;2:3u");
}

#[test]
fn a_keybind_on_shift_with_a_symbol_fires() {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        for keybind in ["ctrl+shift+-=text:one", "super+shift+[=text:two"] {
            assert!(settings.keybinds.apply(keybind).is_some(), "{keybind}");
        }
    });
    let command_shift = Modifiers {
        shift: true,
        ..Modifiers::command()
    };
    program.mac_key(MINUS, control_shift(), "ctrl-_");
    program.mac_key(LEFT_BRACKET, command_shift, "cmd-{");
    assert_eq!(heard_from(&mut program), "onetwo");
}

#[test]
fn a_key_appkit_has_with_other_modifiers_is_not_the_one_gpui_hands_on() {
    let mut program = ListeningProgram::printing("");
    program.mac_key(MINUS, Modifiers::command(), "ctrl-b");
    assert_eq!(heard_from(&mut program), "^B");
}
