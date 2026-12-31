//! What the built `multishell pr send` and `ci send` have in common: whose
//! worktree they ask for, and the lines they refuse.

use multishell_daemon::control::ControlRequest;
use uuid::Uuid;

use super::{WORKTREE, asked_from, ci, described_in, pr, receipt};

struct SendCommand {
    word: &'static str,
    request: fn(Option<&str>, Option<Uuid>) -> ControlRequest,
    flag_not_taken: &'static str,
}

const SEND_COMMANDS: [SendCommand; 2] = [
    SendCommand {
        word: "pr",
        request: |worktree, to| pr::send(worktree, to, [true, true]),
        flag_not_taken: "--sent",
    },
    SendCommand {
        word: "ci",
        request: ci::send,
        flag_not_taken: "--checks",
    },
];

#[test]
fn a_send_names_its_recipients_worktree_else_its_callers() {
    let (caller, recipient) = (Uuid::new_v4(), Uuid::new_v4());
    let named = recipient.to_string();
    let lines: [(&[&str], Uuid, Option<Uuid>); 2] = [
        (&["send"], caller, None),
        (&["send", "--to", &named], recipient, Some(recipient)),
    ];
    for SendCommand { word, request, .. } in SEND_COMMANDS {
        for (words, described, to) in lines {
            let replies = vec![described_in(WORKTREE), receipt()];
            let (_, requests) = asked_from(Some(caller), &[&[word], words].concat(), replies);

            assert_eq!(
                requests,
                [
                    ControlRequest::DescribePane { id: described },
                    request(Some(WORKTREE), to),
                ],
                "{word}"
            );
        }
    }
}

#[test]
fn a_line_a_send_command_does_not_take_is_a_usage_error_that_asks_nothing() {
    for SendCommand {
        word,
        flag_not_taken,
        ..
    } in SEND_COMMANDS
    {
        let lines: [&[&str]; 6] = [
            &[],
            &["list"],
            &["send", "extra"],
            &["send", "--to", "not-an-id"],
            &["send", "--worktree", "main"],
            &["send", flag_not_taken],
        ];
        for words in lines {
            let (output, requests) = asked_from(None, &[&[word], words].concat(), Vec::new());

            let error = &output.standard_error;
            assert_eq!(output.status, 2, "{word} {words:?}");
            assert!(
                error.contains(&format!("multishell {word} send")),
                "{word} {words:?}: {error}"
            );
            assert_eq!(requests, []);
        }
    }
}

#[test]
fn a_send_command_says_it_needs_send_or_that_send_takes_no_words() {
    for SendCommand { word, .. } in SEND_COMMANDS {
        let lines: [(&[&str], String); 3] = [
            (&[], format!("{word} needs: send\n")),
            (&["list"], format!("{word} needs: send\n")),
            (
                &["send", "extra"],
                format!("{word} send takes no words, then its options\n"),
            ),
        ];
        for (words, message) in lines {
            let (output, _) = asked_from(None, &[&[word], words].concat(), Vec::new());

            let error = &output.standard_error;
            assert!(error.contains(&message), "{word} {words:?}: {error}");
        }
    }
}
