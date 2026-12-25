use gpui::KeyBinding;
use multishell_ui::components::context_menu::open_menu_for_test;

use super::mouse_settings::configure;
use super::program_keys::ListeningProgram;
use super::*;

fn bound(keybinds: &[&str]) -> ListeningProgram {
    let mut program = ListeningProgram::printing("");
    configure(&mut program.pane, |settings| {
        for keybind in keybinds {
            let applied = settings.keybinds.apply(keybind);
            assert!(applied.is_some(), "{keybind}");
        }
    });
    program
}

fn heard_after(keybinds: &[&str], keys: &str) -> String {
    let mut program = bound(keybinds);
    program.pane.visual.simulate_keystrokes(keys);
    program.heard()
}

#[test]
fn a_finished_sequence_acts_and_the_shell_hears_none_of_its_keys() {
    let heard = heard_after(&["ctrl+a>n=text:acted"], "ctrl-a n");
    assert!(heard.contains("acted"), "{heard}");
    assert!(!heard.contains("^A"), "{heard}");
}

#[test]
fn a_key_outside_the_sequence_sends_every_key_held_back_and_then_itself() {
    let heard = heard_after(&["ctrl+a>ctrl+b>n=text:acted"], "ctrl-a ctrl-b x n");
    assert!(heard.contains("^A^Bxnthe end"), "{heard}");
}

#[test]
fn a_modifier_going_down_between_its_keys_does_not_end_a_sequence() {
    let mut program = bound(&["ctrl+a>shift+n=text:acted"]);
    program.pane.visual.simulate_keystrokes("ctrl-a");
    program
        .pane
        .visual
        .simulate_modifiers_change(Modifiers::shift());
    program.pane.visual.simulate_keystrokes("shift-n");

    let heard = program.heard();
    assert!(heard.contains("acted"), "{heard}");
    assert!(!heard.contains("^A"), "{heard}");
}

#[test]
fn a_sequence_begun_before_the_keyboard_left_still_gives_up_its_keys_after() {
    let mut program = bound(&["ctrl+a>n=text:acted"]);
    program.pane.visual.simulate_keystrokes("ctrl-a");
    program.pane.visual.deactivate_window();
    program.pane.visual.run_until_parked();
    program.pane.focus();
    program.pane.visual.simulate_keystrokes("x n");

    let heard = program.heard();
    assert!(heard.contains("^Axnthe end"), "{heard}");
}

#[test]
fn a_key_typed_in_an_open_menu_neither_ends_a_sequence_nor_reaches_the_shell() {
    let mut program = bound(&["ctrl+a>n=text:acted"]);
    program.pane.visual.simulate_keystrokes("ctrl-a");
    let menu = program.pane.visual.update(open_menu_for_test);
    program.pane.visual.simulate_keystrokes("n z");
    drop(menu);
    program.pane.visual.simulate_keystrokes("x");

    let heard = program.heard();
    assert!(heard.contains("^Axthe end"), "{heard}");
}

#[test]
fn a_changed_file_forgets_the_sequence_and_the_next_key_is_typed_alone() {
    let mut program = bound(&["ctrl+a>n=text:acted"]);
    program.pane.visual.simulate_keystrokes("ctrl-a");
    program.pane.pane.cx.update(|cx| {
        cx.global_mut::<LoadedSettings>().settings = TerminalSettings::default();
    });
    program.pane.visual.run_until_parked();
    program.pane.visual.simulate_keystrokes("n");

    let heard = program.heard();
    assert!(heard.contains("nthe end"), "{heard}");
    assert!(!heard.contains("^A"), "{heard}");
}

#[test]
fn an_ignoring_catch_all_drops_the_sequence_and_the_key_that_broke_it() {
    let heard = heard_after(
        &["ctrl+a>n=text:acted", "catch_all=ignore", "z=text:after"],
        "ctrl-a x z",
    );
    assert!(heard.contains("afterthe end"), "{heard}");
    assert!(!heard.contains("^A") && !heard.contains('x'), "{heard}");
}

#[test]
fn a_sequence_whose_action_cannot_act_is_sent_as_typed() {
    let heard = heard_after(
        &["performable:ctrl+a>b=copy_to_clipboard", "ctrl+a>c=reset"],
        "ctrl-a b",
    );
    assert!(heard.contains("^Abthe end"), "{heard}");
}

#[test]
fn an_unconsumed_sequence_acts_and_is_sent_as_typed_too() {
    let heard = heard_after(&["unconsumed:ctrl+a>n=text:acted"], "ctrl-a n");
    assert!(heard.contains("acted^Anthe end"), "{heard}");
}

#[test]
fn ending_a_sequence_by_key_sends_the_keys_before_it_alone() {
    let heard = heard_after(
        &["ctrl+a>escape=end_key_sequence", "ctrl+a>n=text:acted"],
        "ctrl-a escape n",
    );
    assert!(heard.contains("^Anthe end"), "{heard}");
    assert!(!heard.contains("ESC"), "{heard}");
}

#[test]
fn chained_actions_run_in_their_order() {
    let heard = heard_after(
        &["ctrl+a>n=text:one", "chain=text: two", "chain=text: three"],
        "ctrl-a n",
    );
    assert!(heard.contains("one two three"), "{heard}");
}

const MOVING: [&str; 3] = [
    "ctrl+a=activate_key_table:moving",
    "moving/h=text:left",
    "moving/escape=deactivate_key_table",
];

#[test]
fn a_key_table_takes_its_keys_until_it_is_left() {
    let heard = heard_after(&MOVING, "h ctrl-a h h x escape h");
    assert!(heard.contains("hleftleftxhthe end"), "{heard}");
}

#[test]
fn a_one_shot_key_table_is_left_by_its_first_key() {
    let heard = heard_after(
        &[
            "ctrl+a=activate_key_table_once:moving",
            "moving/h=text:left",
        ],
        "ctrl-a h h",
    );
    assert!(heard.contains("lefththe end"), "{heard}");
}

#[test]
fn a_sequence_broken_inside_a_key_table_leaves_the_table_active() {
    let heard = heard_after(
        &[
            "ctrl+a=activate_key_table:moving",
            "moving/ctrl+b>n=text:acted",
            "moving/h=text:left",
        ],
        "ctrl-a ctrl-b x h",
    );
    assert!(heard.contains("^Bxleftthe end"), "{heard}");
}

fn bind_find(program: &mut ListeningProgram, key: &'static str) {
    let binding = KeyBinding::new(key, OpenFind, None);
    program.pane.pane.cx.update(|cx| cx.bind_keys([binding]));
}

fn is_finding(program: &mut ListeningProgram) -> bool {
    let pane = &mut program.pane.pane;
    pane.window
        .update(&mut pane.cx, |pane, _, _| pane.find_bar_text().is_some())
        .unwrap()
}

#[test]
fn a_key_a_sequence_waits_for_goes_to_it_before_the_apps_own() {
    let mut program = bound(&["ctrl+a>ctrl+k=text:acted"]);
    bind_find(&mut program, "ctrl-k");

    program.pane.visual.simulate_keystrokes("ctrl-a ctrl-k");
    assert!(!is_finding(&mut program));
    let heard = program.heard();
    assert!(heard.contains("acted"), "{heard}");

    program.pane.visual.simulate_keystrokes("ctrl-k");
    assert!(is_finding(&mut program));
}

#[test]
fn a_key_table_takes_the_keys_it_names_before_the_app_and_leaves_it_the_rest() {
    let mut program = bound(&[
        "ctrl+a=activate_key_table:moving",
        "moving/ctrl+k=text:acted",
        "moving/catch_all=ignore",
    ]);
    bind_find(&mut program, "ctrl-k");
    bind_find(&mut program, "ctrl-j");

    program.pane.visual.simulate_keystrokes("ctrl-a ctrl-k");
    assert!(!is_finding(&mut program));
    let heard = program.heard();
    assert!(heard.contains("acted"), "{heard}");

    program.pane.visual.simulate_keystrokes("ctrl-j");
    assert!(is_finding(&mut program));
}

#[test]
fn a_root_binding_on_one_of_the_apps_keys_is_the_apps() {
    let mut program = bound(&["ctrl+k=text:acted"]);
    bind_find(&mut program, "ctrl-k");

    program.pane.visual.simulate_keystrokes("ctrl-k");

    assert!(is_finding(&mut program));
}
