//! What the built `multishell ci` asks the app for, what it prints and how it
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
    let output = run(&[&["ci"], words].concat(), &environment);
    (output, app.requests())
}

fn receipt() -> ControlReply {
    ControlReply::output(r#"{"itemCount":2}"#.to_owned())
}

fn send(worktree: Option<&str>, to: Option<Uuid>) -> ControlRequest {
    ControlRequest::SendCiFailures {
        worktree: worktree.map(str::to_owned),
        to,
    }
}

#[test]
fn a_send_asks_for_the_worktree_and_pane_named_and_prints_the_receipt() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let lines: [(&[&str], ControlRequest); 2] = [
        (&["send"], send(None, None)),
        (
            &["send", "--to", &id_text, "--worktree", WORKTREE],
            send(Some(WORKTREE), Some(id)),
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
fn a_ci_send_names_its_recipients_worktree_else_its_callers() {
    let (caller, recipient) = (Uuid::new_v4(), Uuid::new_v4());
    let named = recipient.to_string();
    let lines: [(&[&str], Uuid, Option<Uuid>); 2] = [
        (&["send"], caller, None),
        (&["send", "--to", &named], recipient, Some(recipient)),
    ];
    for (words, described, to) in lines {
        let described_there = ControlReply::output(format!(r#"{{"worktree":"{WORKTREE}"}}"#));
        let (_, requests) = asked_from(Some(caller), words, vec![described_there, receipt()]);

        assert_eq!(
            requests,
            [
                ControlRequest::DescribePane { id: described },
                send(Some(WORKTREE), to),
            ]
        );
    }
}

#[test]
fn a_ci_line_it_does_not_take_is_a_usage_error_that_asks_nothing() {
    let lines: [&[&str]; 6] = [
        &[],
        &["list"],
        &["send", "extra"],
        &["send", "--to", "not-an-id"],
        &["send", "--worktree", "main"],
        &["send", "--checks"],
    ];
    for words in lines {
        let (output, requests) = asked_from(None, words, Vec::new());

        assert_eq!(output.status, 2, "{words:?}");
        assert!(
            output.standard_error.contains("multishell ci send"),
            "{words:?}: {}",
            output.standard_error
        );
        assert_eq!(requests, []);
    }
    let (output, _) = asked_from(None, &["list"], Vec::new());
    assert!(output.standard_error.contains("ci needs: send"));
}

#[test]
fn a_refused_ci_send_exits_1_and_says_how_to_have_the_page_read() {
    let nothing = ControlRefusal::NothingToHandoff {
        page: ServicePage::CiRuns,
        id: WORKTREE.to_owned(),
    };

    let (output, _) = asked_from(None, &["send"], vec![ControlReply::refused(nothing)]);

    assert_eq!(output.status, 1);
    assert_eq!(output.standard_output, "");
    let show = format!("`multishell ui show ci {WORKTREE}`");
    let error = &output.standard_error;
    assert!(error.contains(&show), "{error}");
}
