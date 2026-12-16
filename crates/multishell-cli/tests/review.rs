//! What the built `multishell review` asks the app for, and which worktree it
//! names where its line names none.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, ReviewCommentOrder, wire_uuid,
};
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
    let output = run(&[&["review"], words].concat(), &environment);
    (output, app.requests())
}

fn listing() -> ControlReply {
    ControlReply::output("{}".to_owned())
}

fn described_in(worktree: &str) -> ControlReply {
    ControlReply::output(format!(r#"{{"worktree":"{worktree}"}}"#))
}

fn comment(side: DiffSide, lines: [i64; 2], text: &str) -> ReviewCommentOrder {
    ReviewCommentOrder {
        worktree_id: None,
        path: "a.rs".to_owned(),
        side,
        lines,
        text: text.to_owned(),
    }
}

#[test]
fn each_review_command_asks_for_what_its_words_say() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let lines: [(&[&str], ControlRequest); 7] = [
        (
            &["list"],
            ControlRequest::ListReviewComments { worktree: None },
        ),
        (
            &["add", "a.rs", "806-810", "Use a guard."],
            ControlRequest::AddReviewComment {
                order: comment(DiffSide::OnDisk, [806, 810], "Use a guard."),
            },
        ),
        (
            &[
                "add",
                "a.rs",
                "12",
                "Keep it.",
                "--removed",
                "--worktree",
                WORKTREE,
            ],
            ControlRequest::AddReviewComment {
                order: ReviewCommentOrder {
                    worktree_id: Some(WORKTREE.to_owned()),
                    ..comment(DiffSide::Committed, [12, 12], "Keep it.")
                },
            },
        ),
        (
            &["add", "a.rs", "12", "--removed", "--", "- drop this guard"],
            ControlRequest::AddReviewComment {
                order: comment(DiffSide::Committed, [12, 12], "- drop this guard"),
            },
        ),
        (
            &["send", "--to", &id_text, "--worktree", WORKTREE],
            ControlRequest::SendReview {
                worktree: Some(WORKTREE.to_owned()),
                to: Some(id),
            },
        ),
        (
            &["clear", "--sent"],
            ControlRequest::ClearReviewComments {
                worktree: None,
                sent_only: true,
            },
        ),
        (
            &["clear", "--worktree", WORKTREE],
            ControlRequest::ClearReviewComments {
                worktree: Some(WORKTREE.to_owned()),
                sent_only: false,
            },
        ),
    ];
    for (words, request) in lines {
        let (output, requests) = asked_from(None, words, vec![listing()]);

        assert!(output.succeeded(), "{words:?}: {}", output.standard_error);
        assert_eq!(output.standard_output, "{}\n");
        assert_eq!(requests, [request]);
    }
}

#[test]
fn a_line_naming_no_worktree_acts_on_the_one_its_pane_is_in_now() {
    let pane = Uuid::new_v4();
    let worktree = || Some(WORKTREE.to_owned());
    let lines: [(&[&str], ControlRequest); 3] = [
        (
            &["list"],
            ControlRequest::ListReviewComments {
                worktree: worktree(),
            },
        ),
        (
            &["send"],
            ControlRequest::SendReview {
                worktree: worktree(),
                to: None,
            },
        ),
        (
            &["clear"],
            ControlRequest::ClearReviewComments {
                worktree: worktree(),
                sent_only: false,
            },
        ),
    ];
    for (words, request) in lines {
        let (_, requests) = asked_from(Some(pane), words, vec![described_in(WORKTREE), listing()]);

        assert_eq!(
            requests,
            [ControlRequest::DescribePane { id: pane }, request]
        );
    }
}

#[test]
fn a_send_to_a_pane_takes_that_panes_worktree_and_not_the_callers() {
    let recipient = Uuid::new_v4();

    let (_, requests) = asked_from(
        Some(Uuid::new_v4()),
        &["send", "--to", &recipient.to_string()],
        vec![described_in(WORKTREE), listing()],
    );

    assert_eq!(
        requests,
        [
            ControlRequest::DescribePane { id: recipient },
            ControlRequest::SendReview {
                worktree: Some(WORKTREE.to_owned()),
                to: Some(recipient),
            },
        ]
    );
}

#[test]
fn a_worktree_named_is_sent_without_asking_after_the_pane() {
    let (_, requests) = asked_from(
        Some(Uuid::new_v4()),
        &["list", "--worktree", WORKTREE],
        vec![listing()],
    );

    assert_eq!(
        requests,
        [ControlRequest::ListReviewComments {
            worktree: Some(WORKTREE.to_owned())
        }]
    );
}

#[test]
fn a_pane_the_app_does_not_know_leaves_the_choice_to_the_view() {
    let stranger = Uuid::new_v4();

    let (output, requests) = asked_from(
        Some(stranger),
        &["list"],
        vec![
            ControlReply::refused(ControlRefusal::NoPane { id: stranger }),
            listing(),
        ],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(
        requests,
        [
            ControlRequest::DescribePane { id: stranger },
            ControlRequest::ListReviewComments { worktree: None },
        ]
    );
}

#[test]
fn an_add_asks_again_while_the_files_tab_is_still_being_read() {
    let reading = ControlReply::refused(ControlRefusal::FileTabNotRead { id: Uuid::new_v4() });

    let (output, requests) = asked_from(
        None,
        &["add", "a.rs", "1", "Why?"],
        vec![reading, listing()],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0], requests[1]);
}
