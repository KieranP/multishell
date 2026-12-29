//! What the built `multishell` types into, presses in, reads from and waits
//! for in a pane.

use multishell_daemon::control::{
    ControlKey, ControlRefusal, ControlReply, ControlRequest, wire_uuid,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::support::Run;
use super::{WORKTREE, asked_from};

fn asked(words: &[&str], replies: Vec<ControlReply>) -> (Run, Vec<ControlRequest>) {
    asked_from(None, &[&["panes"], words].concat(), replies)
}

fn printed(output: &Run) -> Value {
    assert!(output.succeeded(), "{}", output.standard_error);
    serde_json::from_str(&output.standard_output).unwrap()
}

#[test]
fn typing_pasting_and_pressing_ask_for_what_their_words_say() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let typed = |text: &str, pressing_return| ControlRequest::TypeIntoPane {
        id,
        text: text.to_owned(),
        pressing_return,
    };
    let lines: [(&[&str], ControlRequest); 5] = [
        (&["type", &id_text, "-1"], typed("-1", false)),
        (
            &["type", &id_text, "--enter", "--", "--help"],
            typed("--help", true),
        ),
        (
            &["paste", &id_text, "--", "-x\ny"],
            ControlRequest::PasteIntoPane {
                id,
                text: "-x\ny".to_owned(),
            },
        ),
        (
            &["key", &id_text, "ctrl-c", "-"],
            ControlRequest::PressKeys {
                id,
                keys: vec![
                    ControlKey::parse("ctrl-c").unwrap(),
                    ControlKey::parse("-").unwrap(),
                ],
            },
        ),
        (
            &["read", &id_text, "--scrollback"],
            ControlRequest::ReadPane {
                id,
                including_scrollback: true,
            },
        ),
    ];
    for (words, request) in lines {
        let (output, requests) = asked(words, vec![ControlReply::done()]);
        assert!(output.succeeded(), "{words:?}: {}", output.standard_error);
        assert_eq!(requests, [request]);
    }
}

#[test]
fn a_read_prints_the_last_lines_asked_for_as_json_or_plain() {
    let id = wire_uuid::text(Uuid::new_v4());
    let screen = || vec![ControlReply::output("one\ntwo\nthree\n\n \n".to_owned())];

    let (output, _) = asked(&["read", &id, "--lines", "2"], screen());
    assert_eq!(
        printed(&output),
        json!({ "pane": id, "text": "two\nthree" })
    );
    let (output, _) = asked(&["read", &id, "--plain"], screen());
    assert_eq!(output.standard_output, "one\ntwo\nthree\n");
}

#[test]
fn a_wait_for_text_reads_the_scrollback_once_and_prints_the_newest_line_that_matches() {
    let id = Uuid::new_v4();
    let id_text = wire_uuid::text(id);
    let (output, requests) = asked(
        &[
            "wait",
            &id_text,
            "--text",
            "^passed [0-9]+$",
            "--scrollback",
        ],
        vec![
            ControlReply::output("not passed 1".to_owned()),
            ControlReply::output("passed 1\npassed 2\n$".to_owned()),
        ],
    );

    assert_eq!(
        printed(&output),
        json!({ "pane": id_text, "line": "passed 2" })
    );
    let read = |including_scrollback| ControlRequest::ReadPane {
        id,
        including_scrollback,
    };
    assert_eq!(requests, [read(true), read(false)]);
}

#[test]
fn a_wait_for_a_state_prints_the_pane_once_its_dot_is_that_or_gone() {
    let id = wire_uuid::text(Uuid::new_v4());
    let pane = |state: &str| ControlReply::output(format!(r#"{{"worktree":"{WORKTREE}"{state}}}"#));
    let running = || pane(r#","state":"running""#);

    let (output, requests) = asked(
        &["wait", &id, "--state", "done"],
        vec![running(), pane(r#","state":"done""#)],
    );
    assert_eq!(printed(&output)["state"], "done");
    assert_eq!(requests.len(), 2);

    let (output, _) = asked(&["wait", &id, "--state", "none"], vec![running(), pane("")]);
    assert_eq!(printed(&output), json!({ "worktree": WORKTREE }));
}

#[test]
fn a_wait_that_runs_out_exits_1_saying_how_long_it_was_and_a_refusal_ends_it_at_once() {
    let pane = Uuid::new_v4();
    let id = wire_uuid::text(pane);
    let (output, _) = asked(
        &["wait", &id, "--text", "x", "--timeout", "0.3"],
        vec![ControlReply::output("y".to_owned())],
    );
    assert_eq!(output.status, 1);
    assert_eq!(
        output.standard_error.trim_end(),
        format!("multishell: pane {id} did not get there within 0.3 seconds")
    );

    let refusal = ControlRefusal::NoPane { id: pane };
    let (output, requests) = asked(
        &["wait", &id, "--text", "x"],
        vec![ControlReply::refused(refusal)],
    );
    assert_eq!(output.status, 1);
    assert_eq!(requests.len(), 1);
}

#[test]
fn a_wait_for_no_dot_ends_on_an_answer_that_describes_no_pane_rather_than_taking_it_for_one() {
    let id = wire_uuid::text(Uuid::new_v4());

    let (output, _) = asked(
        &["wait", &id, "--state", "none"],
        vec![ControlReply::output("[]".to_owned())],
    );

    assert_eq!(output.status, 1);
    assert_eq!(output.standard_output, "");
}
