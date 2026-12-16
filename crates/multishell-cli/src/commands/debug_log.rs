//! `debug log`: what the running app logged of itself, which it keeps since it
//! started, so no system log tool is asked and Linux has it too.

use multishell_daemon::control::ControlRequest;
use serde_json::Value;

use super::{DEBUG, not_in_this_build};
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::control::output;
use crate::usage_error::{Failure, Outcome, UsageError};

const DEFAULT_SPAN: &str = "5m";

pub(super) fn run_log(arguments: &[String], environment: &Environment) -> Outcome {
    let LogOrder { seconds, is_plain } = log_order(arguments)?;
    let told = output(&ControlRequest::DebugLog { seconds }, environment)?.unwrap_or_default();
    let lines: Vec<Value> =
        serde_json::from_str(&told).map_err(|error| Failure::Said(error.to_string()))?;
    for line in &lines {
        println!("{}", printed(line, is_plain));
    }
    Ok(0)
}

#[derive(Debug, PartialEq)]
struct LogOrder {
    seconds: u64,
    is_plain: bool,
}

fn log_order(arguments: &[String]) -> Result<LogOrder, UsageError> {
    if arguments.iter().any(|word| word == "--follow") {
        return Err(not_in_this_build(&format!("{DEBUG} log --follow")));
    }
    let options = CommandOptions::parse(arguments, &["since"], &["plain"], DEBUG)?;
    let seconds = seconds_in(options.get("since").unwrap_or(DEFAULT_SPAN))
        .ok_or_else(|| UsageError::new("--since takes a span such as 30s, 5m, 2h or 1d", DEBUG))?;
    Ok(LogOrder {
        seconds,
        is_plain: options.has("plain"),
    })
}

/// `5m`: digits, then one letter for the unit.
fn seconds_in(span: &str) -> Option<u64> {
    let unit = span.chars().last()?;
    let seconds_in_unit = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3_600,
        'd' => 86_400,
        _ => return None,
    };
    let count = span.strip_suffix(unit)?;
    if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    count.parse::<u64>().ok()?.checked_mul(seconds_in_unit)
}

/// One JSON object a line, or the time and the words.
fn printed(line: &Value, is_plain: bool) -> String {
    if !is_plain {
        return line.to_string();
    }
    let text = |key: &str| line[key].as_str().unwrap_or_default().to_owned();
    format!("{} {}", text("timestamp"), text("eventMessage"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(line: &str) -> Result<LogOrder, UsageError> {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        log_order(&words)
    }

    #[test]
    fn a_log_covers_five_minutes_unless_told_a_span_in_seconds_to_days() {
        let seconds = |line: &str| order(line).unwrap().seconds;
        assert_eq!(seconds(""), 300);
        assert_eq!(seconds("--since 30s"), 30);
        assert_eq!(seconds("--since 2h --plain"), 7_200);
        assert_eq!(seconds("--since 1d"), 86_400);
        for span in [
            "5",
            "m",
            "-5m",
            "+5m",
            "5m30s",
            "5w",
            "99999999999999999999d",
        ] {
            assert!(order(&format!("--since={span}")).is_err(), "{span}");
        }
    }

    #[test]
    fn a_line_is_printed_as_json_or_plain() {
        let line = serde_json::json!({
            "timestamp": "2026-12-16T09:57:42Z",
            "eventMessage": "saving the state file: disk full",
        });
        assert_eq!(
            printed(&line, true),
            "2026-12-16T09:57:42Z saving the state file: disk full"
        );
        assert!(printed(&line, false).starts_with('{'));
        assert!(!printed(&line, false).contains('\n'));
    }
}
