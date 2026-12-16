//! `panes`: splitting, selecting and closing a pane, and what is typed into,
//! read from and found in its terminal.

mod pane_text;
mod waiting;

use multishell_daemon::control::{
    ControlKey, ControlRequest, SplitAxis, SplitPaneOrder, wire_uuid,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::PANES;
use crate::Environment;
use crate::arguments::{
    command_to_run, find_action, is_forced, no_options, positionals, split_at_double_dash,
    tab_or_pane_id,
};
use crate::command_options::CommandOptions;
use crate::control::{ask, output, silent};
use crate::json_output::print_json;
use crate::reports::calling_pane;
use crate::usage_error::{Failure, Outcome, UsageError};

pub(super) fn run_panes(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    // Its `--` starts a command, not more words.
    if subcommand == "split" {
        let order = split_order(rest, calling_pane(environment))?;
        return ask(&ControlRequest::SplitPane { order }, environment);
    }
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("select", [id]) => {
            no_options(&option_words, PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            ask(&ControlRequest::SelectPane { id }, environment)
        }
        ("close", [id]) => {
            let force = is_forced(&option_words, PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            ask(&ControlRequest::ClosePane { id, force }, environment)
        }
        ("show", [id]) => {
            no_options(&option_words, PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            ask(&ControlRequest::DescribePane { id }, environment)
        }
        ("type", [id, text]) => {
            let options = CommandOptions::parse(&option_words, &[], &["enter"], PANES)?;
            let request = ControlRequest::TypeIntoPane {
                id: tab_or_pane_id(id, PANES)?,
                text: text.clone(),
                pressing_return: options.has("enter"),
            };
            ask(&request, environment)
        }
        ("paste", [id, text]) => {
            no_options(&option_words, PANES)?;
            let request = ControlRequest::PasteIntoPane {
                id: tab_or_pane_id(id, PANES)?,
                text: text.clone(),
            };
            ask(&request, environment)
        }
        ("key", [id, first, others @ ..]) => {
            no_options(&option_words, PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            let words = std::iter::once(first).chain(others);
            let keys = words.map(|word| key(word)).collect::<Result<_, _>>()?;
            ask(&ControlRequest::PressKeys { id, keys }, environment)
        }
        ("read", [id]) => {
            let id = tab_or_pane_id(id, PANES)?;
            pane_text::read_pane(id, &option_words, environment)
        }
        ("wait", [id]) => {
            let id = tab_or_pane_id(id, PANES)?;
            waiting::wait_for_pane(id, &option_words, environment)
        }
        ("find", [id] | [id, _]) => {
            let action = find_action(words.get(1), &option_words, "panes find", PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            let described = output(&ControlRequest::FindInPane { id, action }, environment)?;
            print_json(&find_bar_of(id, described.as_deref())?)?;
            Ok(0)
        }
        ("clear-status", [id]) => {
            no_options(&option_words, PANES)?;
            let id = tab_or_pane_id(id, PANES)?;
            ask(&ControlRequest::ClearPaneState { id }, environment)
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

/// The pane's id and its find bar, null with none up.
fn find_bar_of(id: Uuid, described: Option<&str>) -> Result<Value, Failure> {
    let pane: Value = described
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or_else(silent)?;
    Ok(json!({ "pane": wire_uuid::text(id), "find": pane.get("find") }))
}

fn key(word: &str) -> Result<ControlKey, UsageError> {
    ControlKey::parse(word).ok_or_else(|| {
        UsageError::new(
            format!(
                "no key {word}; a key is a letter, digit or US punctuation key, or one of {}, \
                 after any of ctrl-, alt-, shift-, cmd-",
                ControlKey::NAMES.join(", ")
            ),
            PANES,
        )
    })
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "panes needs: split, select, close, type, paste, key, show, read, wait, find \
         or clear-status",
        PANES,
    )
}

/// `--tab`'s split, else the calling pane's, else the one in view.
fn split_order(arguments: &[String], calling: Option<Uuid>) -> Result<SplitPaneOrder, UsageError> {
    let (head, command) = split_at_double_dash(arguments);
    let (words, option_words) = positionals(head);
    if !words.is_empty() {
        return Err(UsageError::new(
            "panes split takes no words; a command goes after --",
            PANES,
        ));
    }
    let options =
        CommandOptions::parse(&option_words, &["tab", "agent", "prompt"], &["down"], PANES)?;
    let command = command_to_run(command, &options, PANES)?;
    let tab_id = options
        .get("tab")
        .map(|id| tab_or_pane_id(id, PANES))
        .transpose()?;
    Ok(SplitPaneOrder {
        axis: if options.has("down") {
            SplitAxis::Vertical
        } else {
            SplitAxis::Horizontal
        },
        tab_id,
        pane_id: if tab_id.is_none() { calling } else { None },
        agent_id: options.get("agent").map(str::to_owned),
        task: options.get("prompt").map(str::to_owned),
        command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    const TAB: &str = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";

    #[test]
    fn a_split_goes_right_unless_asked_down_and_names_the_tab_given() {
        let order = split_order(&words(&["--tab", TAB]), None).unwrap();
        assert_eq!(order.axis, SplitAxis::Horizontal);
        assert_eq!(
            order.tab_id.map(|id| id.to_string().to_uppercase()),
            Some(TAB.to_owned())
        );
        let down = split_order(&words(&["--down", "--tab", TAB]), None).unwrap();
        assert_eq!(down.axis, SplitAxis::Vertical);
    }

    #[test]
    fn a_split_with_no_tab_splits_the_calling_pane_and_a_named_tab_ignores_it() {
        let calling = Uuid::new_v4();
        let order = split_order(&[], Some(calling)).unwrap();
        assert_eq!((order.tab_id, order.pane_id), (None, Some(calling)));
        let named = split_order(&words(&["--tab", TAB]), Some(calling)).unwrap();
        assert_eq!(named.pane_id, None);
    }

    #[test]
    fn a_split_takes_its_command_after_the_double_dash_and_no_words_before_it() {
        let order = split_order(&words(&["--", "git", "show"]), None).unwrap();
        assert_eq!(order.command, Some(words(&["git", "show"])));
        assert!(split_order(&words(&["stray"]), None).is_err());
        assert!(split_order(&words(&["--tab", "nope"]), None).is_err());
    }
}
