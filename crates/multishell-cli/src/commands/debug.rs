//! What `debug` asks of the app and prints.

mod following;
mod log;
mod samples;
mod screenshot;
mod scroll;

use std::io::{self, Read};

use multishell_core::shared::command_word::CommandWord;
use multishell_core::shared::system_words::system_words;
use multishell_daemon::control::{ControlRequest, ReportedState, SessionStateReport};

use super::DEBUG;
use crate::Environment;
use crate::arguments::{absolute_path, positionals, tab_or_pane_id};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::outcome::{Failure, Outcome, UsageError};
use crate::usage::{misread_words, subcommand_of};
use log::run_log;
use samples::run_samples;
use screenshot::run_screenshot;
use scroll::run_scroll;

/// What `debug git` prints unless told.
const RUNS_PRINTED: usize = 20;

pub(super) fn run_debug(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(DEBUG, arguments)?;
    let words: Vec<&str> = rest.iter().map(String::as_str).collect();
    let request = match (subcommand, words.as_slice()) {
        ("screenshot", _) => return run_screenshot(rest, environment),
        ("samples", _) => return run_samples(rest, environment),
        ("scroll", _) => return run_scroll(rest, environment),
        ("log", _) => return run_log(rest, environment),
        // Answered once the projects in view are read through it, however long.
        ("services", _) => return ask_without_timeout(&services_request(rest)?, environment),
        ("report", _) => report_request(rest)?,
        ("tools", ["on"]) => ControlRequest::SetDebugTools { enabled: true },
        ("tools", ["off"]) => ControlRequest::SetDebugTools { enabled: false },
        ("info", ["show"]) => ControlRequest::SetDebugInfo { shown: true },
        ("info", ["hide"]) => ControlRequest::SetDebugInfo { shown: false },
        ("memory", []) => ControlRequest::DebugMemory {},
        ("git", _) => {
            let options = CommandOptions::parse(rest, &["last"], &[])?;
            let last = options.count("last")?.unwrap_or(RUNS_PRINTED);
            ControlRequest::DebugGitRuns { last }
        }
        ("mark", [name]) => ControlRequest::MarkDebugSample {
            name: (*name).to_owned(),
        },
        ("notifications", []) => ControlRequest::DebugNotifications {},
        _ => return Err(misread_words(DEBUG, subcommand).into()),
    };
    ask(&request, environment)
}

/// The stand-in goes as text, the app reading it, so its fields stay the app's.
fn services_request(arguments: &[String]) -> Result<ControlRequest, Failure> {
    let json = match arguments {
        [subcommand, source] if subcommand == "stand-in" => Some(stand_in_text(source)?),
        [subcommand] if subcommand == "clear" => None,
        _ => {
            let needs = "debug services needs: stand-in FILE, stand-in - or clear";
            return Err(UsageError::new(needs).into());
        }
    };
    Ok(ControlRequest::StandInServices { json })
}

fn stand_in_text(source: &str) -> Result<String, Failure> {
    if source != "-" && source.starts_with('-') {
        let takes = "debug services stand-in takes a FILE, or - for standard input";
        return Err(UsageError::new(takes).into());
    }
    let mut bytes = Vec::new();
    let read = match source {
        "-" => io::stdin().read_to_end(&mut bytes).map(|_| bytes),
        path => std::fs::read(absolute_path(path)),
    };
    let bytes =
        read.map_err(|error| Failure::Said(format!("reading {source}: {}", system_words(&error))))?;
    String::from_utf8(bytes).map_err(|_| UsageError::new("the stand-in is not UTF-8 text").into())
}

/// Through the app's own handling of a hook's report, so the dot, banner
/// and board follow; prints the pane as it then is.
fn report_request(arguments: &[String]) -> Result<ControlRequest, UsageError> {
    let (words, option_words) = positionals(arguments);
    let [pane, state] = words.as_slice() else {
        return Err(report_needs());
    };
    let state = ReportedState::from_word(state).ok_or_else(report_needs)?;
    let options = CommandOptions::parse(&option_words, &["agent", "message"], &[])?;
    Ok(ControlRequest::ReportPaneState {
        report: Box::new(SessionStateReport {
            pane: Some(tab_or_pane_id(pane)?),
            message: options.get("message").map(str::to_owned),
            agent_id: options.get("agent").map(str::to_owned),
            ..SessionStateReport::new(state)
        }),
    })
}

fn report_needs() -> UsageError {
    UsageError::new(format!(
        "debug report needs PANE_ID and one of: {}",
        ReportedState::word_list()
    ))
}

#[cfg(test)]
mod tests {
    use multishell_daemon::control::wire_uuid;

    use super::*;
    use crate::test_support::{usage_message, words_of};

    #[test]
    fn a_report_names_the_pane_its_state_and_what_the_options_add() {
        let id = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";
        let request = report_request(&words_of(&format!(
            "{id} error --agent claude --message failed"
        )))
        .unwrap();
        let ControlRequest::ReportPaneState { report } = request else {
            panic!("{request:?}");
        };
        assert_eq!(report.state, ReportedState::Error);
        assert_eq!(wire_uuid::text(report.pane.unwrap()), id);
        assert_eq!(report.agent_id.as_deref(), Some("claude"));
        assert_eq!(report.message.as_deref(), Some("failed"));
    }

    #[test]
    fn wrong_words_are_answered_with_the_ones_their_subcommand_takes() {
        let refusal = |line| usage_message(run_debug(&words_of(line), &Environment::new()));
        assert_eq!(refusal("tools maybe"), "debug tools takes on|off");
        assert_eq!(refusal("info"), "debug info takes show|hide");
        assert_eq!(refusal("memory all"), "debug memory takes no words");
        assert_eq!(refusal("mark"), "debug mark takes NAME");
    }

    #[test]
    fn a_report_without_a_known_state_lists_the_states() {
        let error =
            report_request(&words_of("E621E1F8-C36C-495A-93FC-0C247A3E6E5F busy")).unwrap_err();
        assert_eq!(
            error.message,
            "debug report needs PANE_ID and one of: idle, running, attention, done, error"
        );
        assert!(report_request(&[]).is_err());
    }
}
