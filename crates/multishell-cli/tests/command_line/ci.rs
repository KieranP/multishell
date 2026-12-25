//! What the built `multishell ci` asks the app for, what it prints and how it
//! ends.

use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use uuid::Uuid;

use super::{WORKTREE, asked_from, described_in, receipt};

fn send(worktree: Option<&str>, to: Option<Uuid>) -> ControlRequest {
    ControlRequest::SendCiFailures {
        worktree: worktree.map(Into::into),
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
        let (output, requests) = asked_from(None, &[&["ci"], words].concat(), vec![receipt()]);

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
        let replies = vec![described_in(WORKTREE), receipt()];
        let (_, requests) = asked_from(Some(caller), &[&["ci"], words].concat(), replies);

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
        let (output, requests) = asked_from(None, &[&["ci"], words].concat(), Vec::new());

        assert_eq!(output.status, 2, "{words:?}");
        assert!(
            output.standard_error.contains("multishell ci send"),
            "{words:?}: {}",
            output.standard_error
        );
        assert_eq!(requests, []);
    }
    let (output, _) = asked_from(None, &["ci", "list"], Vec::new());
    assert!(output.standard_error.contains("ci needs: send"));
}

#[test]
fn a_refused_ci_send_exits_1_and_says_how_to_have_the_page_read() {
    let nothing = ControlRefusal::NothingToHandoff {
        page: ServicePage::CiRuns,
        id: WORKTREE.into(),
    };

    let (output, _) = asked_from(None, &["ci", "send"], vec![ControlReply::refused(nothing)]);

    assert_eq!(output.status, 1);
    assert_eq!(output.standard_output, "");
    let show = format!("`multishell ui show ci {WORKTREE}`");
    let error = &output.standard_error;
    assert!(error.contains(&show), "{error}");
}
