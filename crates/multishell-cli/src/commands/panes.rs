//! `panes`: splitting, selecting and closing a pane, and what is typed into,
//! read from and found in its terminal.

mod pane_text;
mod waiting;

use multishell_daemon::control::{
    ControlKey, ControlRequest, SplitAxis, SplitPaneOrder, wire_uuid,
};
use serde_json::json;
use uuid::Uuid;

use super::PANES;
use crate::Environment;
use crate::arguments::{
    command_to_run, find_action, is_forced, no_options, positionals, split_at_double_dash,
    tab_or_pane_id,
};
use crate::command_options::CommandOptions;
use crate::control::{ask, described_pane, output};
use crate::json_output::print_json;
use crate::outcome::{Outcome, UsageError};
use crate::reports::calling_pane;
use crate::usage::misread_words;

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
            no_options(&option_words)?;
            let id = tab_or_pane_id(id)?;
            ask(&ControlRequest::SelectPane { id }, environment)
        }
        ("close", [id]) => {
            let force = is_forced(&option_words)?;
            let id = tab_or_pane_id(id)?;
            ask(&ControlRequest::ClosePane { id, force }, environment)
        }
        ("show", [id]) => {
            no_options(&option_words)?;
            let id = tab_or_pane_id(id)?;
            ask(&ControlRequest::DescribePane { id }, environment)
        }
        ("type", [id, text]) => {
            let options = CommandOptions::parse(&option_words, &[], &["enter"])?;
            let request = ControlRequest::TypeIntoPane {
                id: tab_or_pane_id(id)?,
                text: text.clone(),
                pressing_return: options.has("enter"),
            };
            ask(&request, environment)
        }
        ("paste", [id, text]) => {
            no_options(&option_words)?;
            let request = ControlRequest::PasteIntoPane {
                id: tab_or_pane_id(id)?,
                text: text.clone(),
            };
            ask(&request, environment)
        }
        ("key", [id, first, others @ ..]) => {
            no_options(&option_words)?;
            let id = tab_or_pane_id(id)?;
            let words = std::iter::once(first).chain(others);
            let keys = words.map(|word| key(word)).collect::<Result<_, _>>()?;
            ask(&ControlRequest::PressKeys { id, keys }, environment)
        }
        ("read", [id]) => {
            let id = tab_or_pane_id(id)?;
            pane_text::read_pane(id, &option_words, environment)
        }
        ("wait", [id]) => {
            let id = tab_or_pane_id(id)?;
            waiting::wait_for_pane(id, &option_words, environment)
        }
        ("find", [id] | [id, _]) => {
            let action = find_action(words.get(1), &option_words, "panes find")?;
            let id = tab_or_pane_id(id)?;
            let described = output(&ControlRequest::FindInPane { id, action }, environment)?;
            let find = described_pane(described.as_deref())?.find;
            print_json(&json!({ "pane": wire_uuid::text(id), "find": find }))
        }
        ("clear-status", [id]) => {
            no_options(&option_words)?;
            let id = tab_or_pane_id(id)?;
            ask(&ControlRequest::ClearPaneState { id }, environment)
        }
        _ => Err(misread_words(PANES, subcommand, needs_a_subcommand()).into()),
    }
}

fn key(word: &str) -> Result<ControlKey, UsageError> {
    ControlKey::parse(word).ok_or_else(|| {
        UsageError::new(format!(
            "no key {word}; a key is a letter, digit or US punctuation key, or one of {}, \
             after any of ctrl-, alt-, shift-, cmd-",
            ControlKey::NAMES.join(", ")
        ))
    })
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "panes needs: split, select, close, type, paste, key, show, read, wait, find \
         or clear-status",
    )
}

/// `--tab`'s split, else the calling pane's, else the one in view.
fn split_order(arguments: &[String], calling: Option<Uuid>) -> Result<SplitPaneOrder, UsageError> {
    let (head, command) = split_at_double_dash(arguments);
    let (words, option_words) = positionals(head);
    if !words.is_empty() {
        return Err(UsageError::new(
            "panes split takes no words; a command goes after --",
        ));
    }
    let options = CommandOptions::parse(&option_words, &["tab", "agent", "prompt"], &["down"])?;
    let command = command_to_run(command, &options)?;
    let tab_id = options.tab_or_pane_id("tab")?;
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
    use crate::test_support::words;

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
