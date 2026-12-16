//! `panes wait`, polled from here and not held open in the app: each look is
//! a request it answers at once. See Docs/design/agents/command-line.md.

use std::time::{Duration, Instant};

use multishell_daemon::control::{ControlRequest, ReportedState, pretty_json, wire_uuid};
use regex::Regex;
use serde_json::{Value, json};
use uuid::Uuid;

use super::PANES;
use super::pane_text::written_lines;
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::control::output_unless_cut_short;
use crate::reports::state_list;
use crate::standard_output::print_line;
use crate::usage_error::{Failure, Outcome, UsageError};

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
    let options = CommandOptions::parse(
        option_words,
        &["state", "text", "timeout"],
        &["scrollback"],
        PANES,
    )?;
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
            print_line(&found)?;
            return Ok(0);
        }
        std::thread::sleep(LOOK_INTERVAL.min(remaining));
    }
}

fn goal(options: &CommandOptions) -> Result<Goal, UsageError> {
    match (options.get("state"), options.get("text")) {
        (Some(_), None) if options.has("scrollback") => {
            Err(UsageError::new("--scrollback goes with --text", PANES))
        }
        (Some(NO_STATE), None) => Ok(Goal::State(None)),
        (Some(word), None) => {
            let state = ReportedState::from_word(word).ok_or_else(|| {
                UsageError::new(
                    format!("--state takes one of: {NO_STATE}, {}", state_list()),
                    PANES,
                )
            })?;
            // The app keeps no idle state: an idle report takes the dot away.
            Ok(Goal::State((state != ReportedState::Idle).then_some(state)))
        }
        (None, Some(pattern)) => Ok(Goal::Line {
            pattern: Regex::new(pattern).map_err(|_| {
                UsageError::new(
                    format!("--text is no regular expression this reads: {pattern}"),
                    PANES,
                )
            })?,
            reads_scrollback: options.has("scrollback"),
        }),
        _ => Err(UsageError::new(
            "panes wait needs one of --state STATE or --text PATTERN",
            PANES,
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
            Ok(described.filter(|text| shown_state(text) == wanted.map(|it| it.word().to_owned())))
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
                .map(|line| pretty_json(&json!({ "pane": wire_uuid::text(id), "line": line })))
                .transpose()
                .map_err(|error| Failure::Said(error.to_string()))
        }
    }
}

fn shown_state(described: &str) -> Option<String> {
    let pane: Value = serde_json::from_str(described).ok()?;
    pane.get("state")?.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal_of(words: &[&str]) -> Result<Goal, UsageError> {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        goal(&CommandOptions::parse(&words, &["state", "text"], &["scrollback"], PANES).unwrap())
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
        for words in [
            &[][..],
            &["--state", "done", "--text", "x"],
            &["--state", "finished"],
            &["--state", "done", "--scrollback"],
            &["--text", "("],
        ] {
            assert!(goal_of(words).is_err(), "{words:?}");
        }
    }
}
