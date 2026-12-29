use gpui::{Capslock, KeyDownEvent, KeyUpEvent, Keystroke, ModifiersChangedEvent};

use libghostty_vt::mouse::Button;

use super::mouse_settings::configure;
use super::*;

pub(super) const REPORT_ALL_KEYS: &str = "\x1b[>31u";
const REPORT_FOCUS: &str = "\x1b[?1004h";

pub(super) struct ListeningProgram {
    pub(super) pane: PointedPane,
    session: DaemonSession,
}

fn key_down(key: &'static str, is_held: bool) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held,
        prefer_character_input: false,
    }
}

impl ListeningProgram {
    pub(super) fn printing(output: &str) -> ListeningProgram {
        let mut pane = PointedPane::printing("");
        let session = DaemonSession::opened_in(&mut pane.pane);
        pane.focus();
        pane.print(output);
        ListeningProgram { pane, session }
    }

    pub(super) fn key_down(&mut self, key: &'static str, is_held: bool) {
        self.pane.visual.simulate_event(key_down(key, is_held));
    }

    #[cfg(target_os = "macos")]
    pub(super) fn keeps(&mut self, key: &'static str) -> bool {
        let pressed = gpui::PlatformInput::KeyDown(key_down(key, false));
        let update = |window: &mut Window, cx: &mut App| window.dispatch_event(pressed, cx);
        !self.pane.visual.update(update).propagate
    }

    pub(super) fn key_up(&mut self, key: &'static str) {
        self.pane.visual.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
    }

    fn extra_button(&mut self, is_down: bool) {
        self.pane.pane.update(|pane, window, cx| {
            pane.extra_button(Button::Six, is_down, window, cx);
        });
    }

    fn hold(&mut self, modifiers: Modifiers) {
        self.pane.visual.simulate_modifiers_change(modifiers);
    }

    pub(super) fn heard(&mut self) -> String {
        self.pane.pane.update(|pane, _, _| {
            pane.send(b"the end".to_vec());
        });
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
fn control_with_any_key_reaches_the_program_where_the_platform_gives_no_text() {
    for (key, sent) in [
        ("ctrl-_", "^_"),
        ("ctrl-^", "^^"),
        ("ctrl-shift-b", "ESC[98;6u"),
        ("ctrl-i", "ESC[105;5u"),
        ("ctrl-m", "ESC[109;5u"),
        ("ctrl-[", "ESC[91;5u"),
        ("ctrl-b", "^B"),
    ] {
        let mut program = ListeningProgram::printing("");
        program.pane.visual.simulate_keystrokes(key);
        assert_eq!(program.heard().replace("the end", ""), sent, "{key}");
    }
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

#[cfg(target_os = "macos")]
#[test]
fn a_held_arrow_gpui_hands_back_as_new_presses_is_heard_as_a_repeat() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.key_down("up", false);
    program.key_down("up", false);
    program.key_up("up");
    program.key_down("up", false);

    let heard = program.heard();
    let expected = "ESC[1;1:1AESC[1;1:2AESC[1;1:3AESC[1;1:1A";
    assert!(heard.contains(expected), "{heard}");
}

#[test]
fn a_key_pressed_again_after_its_release_went_unheard_is_heard_as_a_press() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    program.key_down("up", false);
    program.hold(Modifiers::command());
    program.hold(Modifiers::none());
    program.key_down("up", false);
    program.key_up("up");
    program.key_down("up", false);
    program.pane.visual.deactivate_window();
    program.pane.focus();
    program.key_down("up", false);

    let heard = program.heard();
    assert_eq!(heard.matches("ESC[1;1:1A").count(), 4, "{heard}");
    assert!(!heard.contains(":2A"), "{heard}");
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
fn a_press_the_program_heard_goes_up_there_and_opens_nothing_whatever_is_held_by_then() {
    for is_link_key in [true, false] {
        let mut program = ListeningProgram::printing("");
        program.pane.print(&format!("\r\x1b[2K{LINK_LINE}"));
        program.pane.print("\x1b[?1000h\x1b[?1006h");
        let held = match is_link_key {
            true => program.pane.link_key(),
            false => Modifiers::shift(),
        };

        program.pane.press(LINK_COLUMN, Modifiers::none());
        let over_link = program.pane.cell(LINK_COLUMN);
        let visual = &mut program.pane.visual;
        visual.simulate_mouse_move(over_link, MouseButton::Left, held);
        let shows_hand = program.pane.shows_hand();
        program.pane.release(LINK_COLUMN, held);

        let heard = program.heard();
        assert_eq!(heard.matches("ESC[<").count(), 2, "{heard}");
        assert!(!shows_hand, "{held:?}");
        assert!(program.pane.opened().is_empty(), "{held:?}");
    }
}

#[test]
fn a_button_past_forward_goes_up_for_the_program_though_shift_is_held_by_then() {
    let mut program = ListeningProgram::printing("\x1b[?1000h\x1b[?1006h");

    program.pane.hover(1, Modifiers::none());
    program.extra_button(true);
    program.hold(Modifiers::shift());
    program.extra_button(false);

    let heard = program.heard();
    assert_eq!(heard.matches("ESC[<").count(), 2, "{heard}");
}

#[test]
fn a_key_a_keybind_took_is_not_heard_going_up() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    program.pane.pane.update(|pane, _, _| {
        pane.settings.keybinds.apply("f5=ignore").unwrap();
    });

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
        .update(|pane, _, _| pane.screen.as_ref().unwrap().selected_text());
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
fn a_program_asking_for_focus_reports_already_on_is_told_again_how_things_stand() {
    let mut program = ListeningProgram::printing(REPORT_FOCUS);

    program.pane.print(REPORT_FOCUS);
    program.pane.print("text\x1b[?1000h");
    program.pane.print("\x1b[?1004l");

    let heard = program.heard();
    assert_eq!(heard.matches("ESC[I").count(), 2, "{heard}");
}

#[test]
fn a_key_from_the_helper_goes_up_again_with_its_modifiers_around_it() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);
    let key = multishell_daemon::control::ControlKey::parse("ctrl-up").unwrap();

    program
        .pane
        .pane
        .update(|pane, window, cx| pane.press_from_helper(&[key], window, cx));

    let heard = program.heard();
    let expected = "ESC[57442;5uESC[1;5:1AESC[1;5:3AESC[57442;1:3u";
    assert!(heard.contains(expected), "{heard}");
}

#[test]
fn a_paste_holding_a_nul_arrives_past_it() {
    let mut program = ListeningProgram::printing("");
    program.pane.pane.update(|pane, _, cx| {
        assert!(pane.paste_unasked("a\0PASTEDWHOLE", cx));
    });

    let heard = program.heard();
    assert!(heard.starts_with('a'), "{heard}");
    assert!(heard.ends_with("PASTEDWHOLEthe end"), "{heard}");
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
    for (remap, expected) in [("ctrl=alt", "ESC[120;3u"), ("ctrl=shift", "x")] {
        let mut program = ListeningProgram::printing("\x1b[>1u");
        configure(&mut program.pane, |settings| {
            settings.key_remaps.apply(remap).unwrap();
        });

        program.key_down("ctrl-x", false);

        let heard = program.heard();
        assert!(heard.starts_with(expected), "{remap}: {heard}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_keys_macos_goes_between_windows_and_opens_emoji_by_are_left_to_it() {
    let mut program = ListeningProgram::printing(REPORT_ALL_KEYS);

    for key in ["cmd-`", "cmd-shift-`", "cmd-~", "ctrl-cmd-space"] {
        assert!(!program.keeps(key), "{key}");
    }
    for key in ["cmd-j", "ctrl-`", "ctrl-space"] {
        assert!(program.keeps(key), "{key}");
    }

    let heard = program.heard();
    assert!(!heard.contains("ESC[96;9"), "{heard}");
    assert!(heard.contains("ESC[96;5"), "{heard}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_keybind_on_a_key_macos_would_take_is_the_panes() {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        assert!(
            settings
                .keybinds
                .apply("cmd+grave_accent=text:acted")
                .is_some()
        );
    });

    assert!(program.keeps("cmd-`"));

    let heard = program.heard();
    assert!(heard.contains("acted"), "{heard}");
}

#[test]
fn escape_clears_a_selection_the_ghostty_file_keeps_while_typing() {
    let is_selected_after = |key: &'static str| {
        let mut program = ListeningProgram::printing("some text");
        configure(&mut program.pane, |settings| {
            settings.typing_clears_selection = false;
        });
        program.pane.pane.press(KeybindAction::SelectAll);
        program.key_down(key, false);
        mouse_settings::selected(&mut program.pane).is_some()
    };

    assert!(is_selected_after("up"));
    assert!(!is_selected_after("escape"));
}

#[test]
fn keys_and_pastes_made_before_the_shell_is_attached_reach_it_first_and_in_order() {
    let mut pane = PointedPane::without_a_screen();
    pane.focus();
    pane.visual.simulate_keystrokes("l s");
    pane.pane.update(|pane, _, cx| {
        assert!(pane.paste(Some("-la".to_owned()), cx));
    });
    pane.visual.simulate_keystrokes("k");
    let session = DaemonSession::opened_in(&mut pane.pane);
    pane.visual.simulate_keystrokes("m");

    let snapshot = SessionUpdate::Snapshot(reattached_panes::snapshot_showing(""));
    pane.pane
        .update(|pane, _, cx| pane.apply(vec![snapshot], cx));
    pane.visual.simulate_keystrokes("x y z");

    assert!(session.echoed_through("xyz").contains("ls-lakmxyz"));
}
