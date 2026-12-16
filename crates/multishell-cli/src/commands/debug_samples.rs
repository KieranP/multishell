//! `debug samples`: the newest the debug tools took, each as it lands, or all of
//! them summed up.

use std::time::Duration;

use multishell_daemon::control::ControlRequest;
use serde_json::Value;

use super::DEBUG;
use super::following::{Following, follow, number_after, print_lines, records};
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// What `--summary` covers unless told: a minute.
const SAMPLES_SUMMED: usize = 60;

#[derive(Debug, PartialEq)]
enum SamplesOrder {
    Newest(usize),
    Summary(usize),
    Follow {
        /// Printed first, and not counted.
        last: Option<usize>,
        stop_after: Option<usize>,
    },
}

pub(super) fn run_samples(arguments: &[String], environment: &Environment) -> Outcome {
    match samples_order(arguments)? {
        SamplesOrder::Newest(last) => ask(&ControlRequest::DebugSamples { last }, environment),
        SamplesOrder::Summary(last) => ask(&ControlRequest::DebugSummary { last }, environment),
        SamplesOrder::Follow { last, stop_after } => {
            let newest = ControlRequest::DebugSamples {
                last: last.unwrap_or(1),
            };
            let backlog = records(&newest, environment)?;
            if last.is_some()
                && !print_lines(backlog.iter().map(|record| record.value.to_string()))?
            {
                return Ok(0);
            }
            let following = Following {
                next: number_after(&backlog),
                stop_after,
                look_back: &samples_landed_in,
                line_of: &Value::to_string,
            };
            follow(following, environment)
        }
    }
}

/// One a second at most, with one more for the part of a second at each end.
fn samples_landed_in(span: Duration) -> ControlRequest {
    let seconds = usize::try_from(span.as_secs()).unwrap_or(usize::MAX);
    ControlRequest::DebugSamples {
        last: seconds.saturating_add(2),
    }
}

fn samples_order(arguments: &[String]) -> Result<SamplesOrder, UsageError> {
    let options =
        CommandOptions::parse(arguments, &["last", "count"], &["follow", "summary"], DEBUG)?;
    let last = options.count("last")?;
    let stop_after = options.count("count")?;
    let is_following = options.has("follow");
    if options.has("summary") {
        if is_following || stop_after.is_some() {
            return Err(UsageError::new(
                "--summary sums up past samples; --follow and --count go together",
                DEBUG,
            ));
        }
        return Ok(SamplesOrder::Summary(last.unwrap_or(SAMPLES_SUMMED)));
    }
    if is_following {
        return Ok(SamplesOrder::Follow { last, stop_after });
    }
    if stop_after.is_some() {
        return Err(UsageError::new("--count goes with --follow", DEBUG));
    }
    Ok(SamplesOrder::Newest(last.unwrap_or(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(line: &str) -> Result<SamplesOrder, UsageError> {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        samples_order(&words)
    }

    #[test]
    fn samples_are_the_newest_one_a_summary_of_a_minute_or_followed_from_now() {
        assert_eq!(order(""), Ok(SamplesOrder::Newest(1)));
        assert_eq!(order("--last 3"), Ok(SamplesOrder::Newest(3)));
        assert_eq!(order("--summary"), Ok(SamplesOrder::Summary(60)));
        assert_eq!(order("--summary --last 9"), Ok(SamplesOrder::Summary(9)));
        let followed = |last, stop_after| Ok(SamplesOrder::Follow { last, stop_after });
        assert_eq!(order("--follow"), followed(None, None));
        assert_eq!(
            order("--follow --last 5 --count 2"),
            followed(Some(5), Some(2))
        );
    }

    #[test]
    fn a_count_needs_follow_and_a_summary_takes_neither() {
        let said = |line: &str| order(line).unwrap_err().message;
        assert_eq!(said("--count 2"), "--count goes with --follow");
        for line in ["--summary --follow", "--summary --count 2"] {
            assert_eq!(
                said(line),
                "--summary sums up past samples; --follow and --count go together"
            );
        }
        assert_eq!(
            said("--follow --count 0"),
            "--count takes a count above zero"
        );
    }

    #[test]
    fn a_look_asks_for_more_the_longer_the_last_was_ago() {
        let last = |span| match samples_landed_in(span) {
            ControlRequest::DebugSamples { last } => last,
            request => panic!("{request:?}"),
        };
        assert_eq!(last(Duration::ZERO), 2);
        assert_eq!(last(Duration::from_millis(1_020)), 3);
        assert_eq!(last(Duration::from_secs(60)), 62);
    }
}
