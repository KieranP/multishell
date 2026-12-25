use multishell_daemon::control::ControlKey;

use super::*;

fn act(
    pane: &mut DrawnPane,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>),
) {
    pane.window.update(&mut pane.cx, act).unwrap();
    pane.cx.run_until_parked();
}

fn keys(words: &[&str]) -> Vec<ControlKey> {
    let parsed = words.iter().map(|word| ControlKey::parse(word));
    parsed.collect::<Option<_>>().unwrap()
}

#[test]
fn text_and_keys_from_the_helper_reach_the_program_as_typed() {
    let mut pane = DrawnPane::new("", (None, 13.0));
    let session = DaemonSession::opened_in(&mut pane);

    act(&mut pane, |pane, window, cx| {
        assert!(pane.type_from_helper("one", true, window, cx));
    });
    session.echoed_times(2, "one");

    act(&mut pane, |pane, window, cx| {
        assert!(pane.press_from_helper(&keys(&["T", "shift-2", "alt-b"]), window, cx));
        assert!(pane.paste_from_helper("end", cx));
    });
    session.echoed_through("end");
    let on_the_settled_screen = "T@^[bend";
    session.echoed_through(on_the_settled_screen);
}

#[test]
fn a_key_from_the_helper_runs_the_keybind_it_is_bound_to() {
    let mut pane = DrawnPane::new("keybind = alt+b=text:bound", (None, 13.0));
    let session = DaemonSession::opened_in(&mut pane);

    act(&mut pane, |pane, window, cx| {
        pane.press_from_helper(&keys(&["alt-b", "enter"]), window, cx);
        pane.type_from_helper("end", false, window, cx);
    });

    let echoed = session.echoed_through("end");
    assert!(echoed.contains("bound\r\n"), "{echoed:?}");
    assert!(!echoed.contains("^["), "{echoed:?}");
}

#[test]
fn nothing_from_the_helper_reaches_a_pane_with_no_screen_yet() {
    let mut pane = DrawnPane::new("", (None, 13.0));

    act(&mut pane, |pane, window, cx| {
        pane.screen = None;
        assert!(!pane.type_from_helper("one", true, window, cx));
        assert!(!pane.press_from_helper(&keys(&["a"]), window, cx));
        assert!(!pane.paste_from_helper("one", cx));
        assert_eq!(pane.text(true), None);
    });
}

#[test]
fn a_paste_from_the_helper_the_user_would_be_asked_about_is_pasted_unasked() {
    let mut pane = DrawnPane::new("", (None, 13.0));
    let session = DaemonSession::opened_in(&mut pane);

    act(&mut pane, |pane, window, cx| {
        assert!(pane.paste_from_helper("one\ntwo", cx));
        pane.type_from_helper("end", false, window, cx);
    });

    let echoed = session.echoed_through("end");
    assert!(
        echoed.contains("one") && echoed.contains("two"),
        "{echoed:?}"
    );
}
