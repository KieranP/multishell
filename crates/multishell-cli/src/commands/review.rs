//! `review`: the Review page's list, a composer's Add, Send and Clear sent.

use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::control::{ControlRequest, ReviewCommentOrder};

use super::REVIEW;
use crate::Environment;
use crate::arguments::positionals;
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_once_read};
use crate::outcome::{Outcome, UsageError};
use crate::usage::{misread_words, subcommand_of};
use crate::worktree_option::worktree_option;

pub(super) fn run_review(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(REVIEW, arguments)?;
    let (words, option_words) = positionals(rest);
    let options = |valued: &[&'static str], flags: &[&'static str]| {
        CommandOptions::parse(&option_words, valued, flags)
    };
    match (subcommand, words.as_slice()) {
        ("list", []) => {
            let options = options(&["worktree"], &[])?;
            let worktree = worktree_option(&options, None, environment)?;
            ask(
                &ControlRequest::ListReviewComments { worktree },
                environment,
            )
        }
        ("add", [path, lines, text]) => {
            let options = options(&["worktree"], &["removed"])?;
            let lines = review_lines(lines)?;
            let order = ReviewCommentOrder {
                worktree: worktree_option(&options, None, environment)?,
                path: path.clone(),
                side: if options.has("removed") {
                    DiffSide::Committed
                } else {
                    DiffSide::OnDisk
                },
                lines,
                text: text.clone(),
            };
            // A tab just opened may still be reading its rows.
            ask_once_read(
                &ControlRequest::AddReviewComment { order },
                None,
                environment,
            )
        }
        ("send", []) => {
            let options = options(&["worktree", "to"], &[])?;
            let to = options.tab_or_pane_id("to")?;
            let worktree = worktree_option(&options, to, environment)?;
            ask(&ControlRequest::SendReview { worktree, to }, environment)
        }
        ("clear", []) => {
            let options = options(&["worktree"], &["sent"])?;
            let request = ControlRequest::ClearReviewComments {
                worktree: worktree_option(&options, None, environment)?,
                sent_only: options.has("sent"),
            };
            ask(&request, environment)
        }
        _ => Err(misread_words(REVIEW, subcommand).into()),
    }
}

/// `806` or `806-810`, numbers from 1 with the first no later than the last.
fn review_lines(text: &str) -> Result<[i64; 2], UsageError> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    match (first.parse(), last.parse()) {
        (Ok(first), Ok(last)) if first >= 1 && first <= last => Ok([first, last]),
        _ => Err(UsageError::new(format!(
            "not lines: {text}; give one number or FIRST-LAST"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{usage_message, words_of};

    #[test]
    fn wrong_words_are_answered_with_the_ones_their_subcommand_takes() {
        let refusal = |line| usage_message(run_review(&words_of(line), &Environment::new()));
        assert_eq!(
            refusal("add src/lib.rs 12"),
            "review add takes PATH LINES TEXT, then its options"
        );
        assert_eq!(
            refusal("send now"),
            "review send takes no words, then its options"
        );
    }

    #[test]
    fn lines_are_one_number_or_a_first_and_last_in_order_from_one() {
        assert_eq!(review_lines("806"), Ok([806, 806]));
        assert_eq!(review_lines("806-810"), Ok([806, 810]));
        for text in ["0", "9-3", "1-2-3", "-4", "4-", "x"] {
            assert_eq!(
                review_lines(text).unwrap_err().message,
                format!("not lines: {text}; give one number or FIRST-LAST")
            );
        }
    }
}
