//! What the built `multishell ci` asks the app for, what it prints and how it
//! ends.

use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use uuid::Uuid;

use super::{WORKTREE, asked_from, receipt};

pub(super) fn send(worktree: Option<&str>, to: Option<Uuid>) -> ControlRequest {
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
