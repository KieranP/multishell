//! `panes read`, and the pane's lines as a wait looks through them.

use multishell_daemon::control::{ControlRequest, wire_uuid};
use serde_json::json;
use uuid::Uuid;

use super::PANES;
use crate::Environment;
use crate::command_options::CommandOptions;
use crate::control::output;
use crate::json_output::print_json;
use crate::standard_output::print_line;
use crate::usage_error::Outcome;

pub(super) fn read_pane(id: Uuid, option_words: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(option_words, &["lines"], &["scrollback", "plain"], PANES)?;
    let last_lines = options.count("lines")?;
    let request = ControlRequest::ReadPane {
        id,
        including_scrollback: options.has("scrollback"),
    };
    let text = output(&request, environment)?.unwrap_or_default();
    let lines = written_lines(&text);
    let first = last_lines.map_or(0, |count| lines.len().saturating_sub(count));
    let text = lines[first..].join("\n");
    if options.has("plain") {
        print_line(&text)?;
    } else {
        print_json(&json!({ "pane": wire_uuid::text(id), "text": text }))?;
    }
    Ok(0)
}

/// The blank lines below the last written are left out, as a screen not yet
/// filled has.
pub(super) fn written_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_blank_lines_at_the_end_are_left_out() {
        assert_eq!(written_lines("\na\n\nb \n  \n\n"), ["", "a", "", "b "]);
        assert!(written_lines("\n \n").is_empty());
    }
}
