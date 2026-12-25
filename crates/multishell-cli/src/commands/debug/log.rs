//! `debug log`: what the running app logged of itself, which it keeps since it
//! started, so no system log tool is asked and Linux has it too.

use std::time::Duration;

use multishell_daemon::control::ControlRequest;
use serde_json::Value;

use super::following::{Following, follow, number_after, print_lines, records};
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::outcome::{Outcome, UsageError};

const DEFAULT_SPAN: &str = "5m";
/// Longer than any app runs, for the number of its newest line.
const WHOLE_RUN: Duration = Duration::from_secs(u32::MAX as u64);

pub(super) fn run_log(arguments: &[String], environment: &Environment) -> Outcome {
    let LogOrder { span, is_plain } = log_order(arguments)?;
    let line_of = |line: &Value| printed(line, is_plain);
    let LogSpan::Past(span) = span else {
        let kept = records(&lines_logged_in(WHOLE_RUN), environment)?;
        let following = Following {
            next: number_after(&kept),
            stop_after: None,
            look_back: &lines_logged_since_a_look,
            line_of: &line_of,
        };
        return follow(following, environment);
    };
    let past = records(&lines_logged_in(span), environment)?;
    print_lines(past.iter().map(|record| line_of(&record.value)))
}

fn lines_logged_in(span: Duration) -> ControlRequest {
    ControlRequest::DebugLog {
        seconds: span.as_secs(),
    }
}

/// With room for the app's answer to the last look and this one's way there.
fn lines_logged_since_a_look(ago: Duration) -> ControlRequest {
    lines_logged_in(ago.saturating_add(Duration::from_secs(2)))
}

#[derive(Debug, PartialEq)]
struct LogOrder {
    span: LogSpan,
    is_plain: bool,
}

#[derive(Debug, PartialEq)]
enum LogSpan {
    Past(Duration),
    FromNow,
}

fn log_order(arguments: &[String]) -> Result<LogOrder, UsageError> {
    let options = CommandOptions::parse(arguments, &["since"], &["follow", "plain"])?;
    let is_following = options.has("follow");
    let since = options.get("since");
    if is_following && since.is_some() {
        return Err(UsageError::new(
            "--since is for a past span; --follow reads from now",
        ));
    }
    let span = span_of(since.unwrap_or(DEFAULT_SPAN))
        .ok_or_else(|| UsageError::new("--since takes a span such as 30s, 5m, 2h or 1d"))?;
    Ok(LogOrder {
        span: if is_following {
            LogSpan::FromNow
        } else {
            LogSpan::Past(span)
        },
        is_plain: options.has("plain"),
    })
}

/// `5m`: digits, then one letter for the unit.
fn span_of(span: &str) -> Option<Duration> {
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
    let seconds = count.parse::<u64>().ok()?.checked_mul(seconds_in_unit)?;
    Some(Duration::from_secs(seconds))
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
    use crate::test_support::words_of;

    fn order(line: &str) -> Result<LogOrder, UsageError> {
        log_order(&words_of(line))
    }

    #[test]
    fn a_log_covers_five_minutes_unless_told_a_span_in_seconds_to_days() {
        let span = |line: &str| order(line).unwrap().span;
        assert_eq!(span(""), LogSpan::Past(Duration::from_secs(300)));
        assert_eq!(span("--since 30s"), LogSpan::Past(Duration::from_secs(30)));
        assert_eq!(
            span("--since 2h --plain"),
            LogSpan::Past(Duration::from_secs(7_200))
        );
        assert_eq!(
            span("--since 1d"),
            LogSpan::Past(Duration::from_secs(86_400))
        );
        for span in [
            "5",
            "m",
            "-5m",
            "+5m",
            "5m30s",
            "5w",
            "99999999999999999999d",
        ] {
            assert_eq!(
                order(&format!("--since {span}")).unwrap_err().message,
                "--since takes a span such as 30s, 5m, 2h or 1d",
                "{span}"
            );
        }
    }

    #[test]
    fn following_reads_from_now_so_it_takes_no_span() {
        assert_eq!(
            order("--follow --plain"),
            Ok(LogOrder {
                span: LogSpan::FromNow,
                is_plain: true,
            })
        );
        assert_eq!(
            order("--follow --since 5m").unwrap_err().message,
            "--since is for a past span; --follow reads from now"
        );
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
