//! What the built `multishell pr` asks the app for, what it prints and how it
//! ends.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest, wire_uuid};
use support::{Listener, Run, run};
use uuid::Uuid;

const WORKTREE: &str = "w-89abcdef";

fn asked_from(
    pane: Option<Uuid>,
    words: &[&str],
    replies: Vec<ControlReply>,
) -> (Run, Vec<ControlRequest>) {
    let app = Listener::answering(replies);
    let socket = app.path_text();
    let pane = pane.map(wire_uuid::text);
    let mut environment = vec![("MULTISHELL_CONTROL_SOCKET", socket.as_str())];
    environment.extend(pane.as_deref().map(|pane| ("MULTISHELL_PANE_ID", pane)));
    let output = run(&[&["pr"], words].concat(), &environment);
    (output, app.requests())
}

fn receipt() -> ControlReply {
    ControlReply::output(r#"{"itemCount":2}"#.to_owned())
}

fn described_in(worktree: &str) -> ControlReply {
    ControlReply::output(format!(r#"{{"worktree":"{worktree}"}}"#))
}

fn send(worktree: Option<&str>, to: Option<Uuid>, kinds: [bool; 2]) -> ControlRequest {
    let [includes_checks, includes_threads] = kinds;
    ControlRequest::SendPullRequestFeedback {
        worktree: worktree.map(str::to_owned),
        to,
        includes_checks,
        includes_threads,
    }
}

#[test]
fn one_flag_sends_its_kind_alone_and_neither_or_both_sends_both() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let lines: [(&[&str], ControlRequest); 5] = [
        (&["send"], send(None, None, [true, true])),
        (&["send", "--checks"], send(None, None, [true, false])),
        (&["send", "--threads"], send(None, None, [false, true])),
        (
            &["send", "--checks", "--threads"],
            send(None, None, [true, true]),
        ),
        (
            &["send", "--to", &id_text, "--worktree", WORKTREE],
            send(Some(WORKTREE), Some(id), [true, true]),
        ),
    ];
    for (words, request) in lines {
        let (output, requests) = asked_from(None, words, vec![receipt()]);

        assert!(output.succeeded(), "{words:?}: {}", output.standard_error);
        assert_eq!(output.standard_output, "{\"itemCount\":2}\n");
        assert_eq!(requests, [request]);
    }
}

#[test]
fn a_send_names_its_recipients_worktree_else_its_callers() {
    let (caller, recipient) = (Uuid::new_v4(), Uuid::new_v4());
    let named = recipient.to_string();
    let lines: [(&[&str], Uuid, Option<Uuid>); 2] = [
        (&["send"], caller, None),
        (&["send", "--to", &named], recipient, Some(recipient)),
    ];
    for (words, described, to) in lines {
        let replies = vec![described_in(WORKTREE), receipt()];
        let (_, requests) = asked_from(Some(caller), words, replies);

        assert_eq!(
            requests,
            [
                ControlRequest::DescribePane { id: described },
                send(Some(WORKTREE), to, [true, true]),
            ]
        );
    }
}

#[test]
fn a_line_it_does_not_take_is_a_usage_error_that_asks_nothing() {
    let lines: [&[&str]; 6] = [
        &[],
        &["list"],
        &["send", "extra"],
        &["send", "--to", "not-an-id"],
        &["send", "--worktree", "main"],
        &["send", "--sent"],
    ];
    for words in lines {
        let (output, requests) = asked_from(None, words, Vec::new());

        assert_eq!(output.status, 2, "{words:?}");
        assert!(
            output.standard_error.contains("multishell pr send"),
            "{words:?}: {}",
            output.standard_error
        );
        assert_eq!(requests, []);
    }
    let (output, _) = asked_from(None, &["list"], Vec::new());
    assert!(output.standard_error.contains("pr needs: send"));
}

#[test]
fn a_refused_send_exits_1_and_says_why() {
    let nothing = ControlRefusal::NothingToHandoff {
        page: ServicePage::PullRequest,
        id: WORKTREE.to_owned(),
    };

    let (output, _) = asked_from(None, &["send"], vec![ControlReply::refused(nothing)]);

    assert_eq!(output.status, 1);
    assert_eq!(output.standard_output, "");
    assert!(
        output
            .standard_error
            .contains("has no failing check or unresolved thread checked"),
        "{}",
        output.standard_error
    );
}
