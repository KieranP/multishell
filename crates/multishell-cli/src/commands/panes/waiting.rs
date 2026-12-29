//! `panes wait`, polled from here and not held open in the app: each look is
//! a request it answers at once. See docs/design/agents/command-line.md.

use std::time::{Duration, Instant};

use multishell_core::shared::command_word::CommandWord;
use multishell_core::shared::json::pretty_text;
use multishell_daemon::control::{ControlRequest, ReportedState, wire_uuid};
use regex::Regex;
use serde_json::json;
use uuid::Uuid;

use super::pane_text::written_lines;
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::control::{described_pane, output_unless_cut_short};
use crate::outcome::{Failure, Outcome, UsageError};
use crate::standard_output::print_line;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const LOOK_INTERVAL: Duration = Duration::from_millis(250);
/// What `--state` takes beyond the states: the pane showing no dot.
const NO_STATE: &str = "none";

/// What a wait is for.
#[derive(Debug)]
enum Goal {
    /// The pane's dot; `None` waits for it to show none.
    State(Option<ReportedState>),
    Line {
        pattern: Regex,
        /// Until the first look has read it: the app reads it on its main
        /// thread, megabytes a look.
        reads_scrollback: bool,
    },
}

pub(super) fn wait_for_pane(
    id: Uuid,
    option_words: &[String],
    environment: &Environment,
) -> Outcome {
    let options =
        CommandOptions::parse(option_words, &["state", "text", "timeout"], &["scrollback"])?;
    let timeout = options.seconds("timeout")?.unwrap_or(DEFAULT_TIMEOUT);
    let mut goal = goal(&options)?;
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Said(format!(
                "pane {} did not get there within {} seconds",
                wire_uuid::text(id),
                timeout.as_secs_f64()
            )));
        }
        if let Some(found) = look(id, &mut goal, remaining, environment)? {
            return print_line(&found);
        }
        std::thread::sleep(LOOK_INTERVAL.min(remaining));
    }
}

fn goal(options: &CommandOptions) -> Result<Goal, UsageError> {
    match (options.get("state"), options.get("text")) {
        (Some(_), None) if options.has("scrollback") => {
            Err(UsageError::new("--scrollback goes with --text"))
        }
        (Some(NO_STATE), None) => Ok(Goal::State(None)),
        (Some(word), None) => {
            let state = ReportedState::from_word(word).ok_or_else(|| {
                UsageError::new(format!(
                    "--state takes one of: {NO_STATE}, {}",
                    ReportedState::word_list()
                ))
            })?;
            // The app keeps no idle state: an idle report takes the dot away.
            Ok(Goal::State((state != ReportedState::Idle).then_some(state)))
        }
        (None, Some(pattern)) => Ok(Goal::Line {
            pattern: Regex::new(pattern).map_err(|_| {
                UsageError::new(format!(
                    "--text is no regular expression this reads: {pattern}"
                ))
            })?,
            reads_scrollback: options.has("scrollback"),
        }),
        _ => Err(UsageError::new(
            "panes wait needs one of --state STATE or --text PATTERN",
        )),
    }
}

/// What the wait prints once it is there: the pane, or its newest line that
/// matches.
fn look(
    id: Uuid,
    goal: &mut Goal,
    remaining: Duration,
    environment: &Environment,
) -> Result<Option<String>, Failure> {
    match goal {
        Goal::State(wanted) => {
            let request = ControlRequest::DescribePane { id };
            let described = output_unless_cut_short(&request, environment, remaining)?;
            let Some(text) = described else {
                return Ok(None);
            };
            let shown = described_pane(Some(&text))?.state;
            Ok((shown.as_deref() == wanted.map(ReportedState::word)).then_some(text))
        }
        Goal::Line {
            pattern,
            reads_scrollback,
        } => {
            let request = ControlRequest::ReadPane {
                id,
                including_scrollback: *reads_scrollback,
            };
            let Some(text) = output_unless_cut_short(&request, environment, remaining)? else {
                return Ok(None);
            };
            *reads_scrollback = false;
            let mut newest_first = written_lines(&text).into_iter().rev();
            newest_first
                .find(|line| pattern.is_match(line))
                .map(|line| pretty_text(&json!({ "pane": wire_uuid::text(id), "line": line })))
                .transpose()
                .map_err(|error| Failure::Said(error.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::words;

    fn goal_of(line: &[&str]) -> Result<Goal, UsageError> {
        goal(&CommandOptions::parse(&words(line), &["state", "text"], &["scrollback"]).unwrap())
    }

    #[test]
    fn idle_and_none_both_wait_for_no_dot() {
        for word in ["idle", "none"] {
            assert!(matches!(goal_of(&["--state", word]), Ok(Goal::State(None))));
        }
        assert!(matches!(
            goal_of(&["--state", "done"]),
            Ok(Goal::State(Some(ReportedState::Done)))
        ));
    }

    #[test]
    fn a_wait_is_for_one_state_or_one_pattern_the_scrollback_going_with_a_pattern() {
        for line in [
            &[][..],
            &["--state", "done", "--text", "x"],
            &["--state", "finished"],
            &["--state", "done", "--scrollback"],
            &["--text", "("],
        ] {
            assert!(goal_of(line).is_err(), "{line:?}");
        }
    }
}
