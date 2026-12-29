//! What the built `multishell pr` asks the app for, what it prints and how it
//! ends.

use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use uuid::Uuid;

use super::{WORKTREE, asked_from, receipt};

pub(super) fn send(worktree: Option<&str>, to: Option<Uuid>, kinds: [bool; 2]) -> ControlRequest {
    let [includes_checks, includes_threads] = kinds;
    ControlRequest::SendPullRequestFeedback {
        worktree: worktree.map(Into::into),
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
        let (output, requests) = asked_from(None, &[&["pr"], words].concat(), vec![receipt()]);

        assert!(output.succeeded(), "{words:?}: {}", output.standard_error);
        assert_eq!(output.standard_output, "{\"itemCount\":2}\n");
        assert_eq!(requests, [request]);
    }
}

#[test]
fn a_refused_send_exits_1_and_says_why() {
    let nothing = ControlRefusal::NothingToHandoff {
        page: ServicePage::PullRequest,
        id: WORKTREE.into(),
    };

    let (output, _) = asked_from(None, &["pr", "send"], vec![ControlReply::refused(nothing)]);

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
