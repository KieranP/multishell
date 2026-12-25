//! What the built `multishell review` asks the app for, and which worktree it
//! names where its line names none.

use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, ReviewCommentOrder,
};
use uuid::Uuid;

use super::{WORKTREE, asked_from, described_in};

fn listing() -> ControlReply {
    ControlReply::output("{}".to_owned())
}

fn comment(side: DiffSide, lines: [i64; 2], text: &str) -> ReviewCommentOrder {
    ReviewCommentOrder {
        worktree: None,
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
                    worktree: Some(WORKTREE.into()),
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
                worktree: Some(WORKTREE.into()),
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
                worktree: Some(WORKTREE.into()),
                sent_only: false,
            },
        ),
    ];
    for (words, request) in lines {
        let (output, requests) = asked_from(None, &[&["review"], words].concat(), vec![listing()]);

        assert!(output.succeeded(), "{words:?}: {}", output.standard_error);
        assert_eq!(output.standard_output, "{}\n");
        assert_eq!(requests, [request]);
    }
}

#[test]
fn a_line_naming_no_worktree_acts_on_the_one_its_pane_is_in_now() {
    let pane = Uuid::new_v4();
    let worktree = || Some(WORKTREE.into());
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
        let (_, requests) = asked_from(
            Some(pane),
            &[&["review"], words].concat(),
            vec![described_in(WORKTREE), listing()],
        );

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
        &["review", "send", "--to", &recipient.to_string()],
        vec![described_in(WORKTREE), listing()],
    );

    assert_eq!(
        requests,
        [
            ControlRequest::DescribePane { id: recipient },
            ControlRequest::SendReview {
                worktree: Some(WORKTREE.into()),
                to: Some(recipient),
            },
        ]
    );
}

#[test]
fn a_worktree_named_is_sent_without_asking_after_the_pane() {
    let (_, requests) = asked_from(
        Some(Uuid::new_v4()),
        &["review", "list", "--worktree", WORKTREE],
        vec![listing()],
    );

    assert_eq!(
        requests,
        [ControlRequest::ListReviewComments {
            worktree: Some(WORKTREE.into())
        }]
    );
}

#[test]
fn a_pane_the_app_does_not_know_leaves_the_choice_to_the_view() {
    let stranger = Uuid::new_v4();

    let (output, requests) = asked_from(
        Some(stranger),
        &["review", "list"],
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
        &["review", "add", "a.rs", "1", "Why?"],
        vec![reading, listing()],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0], requests[1]);
}

#[test]
fn a_pane_described_without_its_worktree_stops_the_command_rather_than_acting_on_the_view() {
    for described in [
        ControlReply::done(),
        ControlReply::output("not json".to_owned()),
        ControlReply::output(r#"{"id":"p"}"#.to_owned()),
    ] {
        let (output, requests) = asked_from(
            Some(Uuid::new_v4()),
            &["review", "clear"],
            vec![described, listing()],
        );

        assert_eq!(output.status, 1);
        assert!(!output.standard_error.is_empty());
        assert_eq!(requests.len(), 1, "{requests:?}");
    }
}
