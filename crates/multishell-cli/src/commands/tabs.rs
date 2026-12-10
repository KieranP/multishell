//! `tabs open` and `tabs select`.

use multishell_daemon::control::{ControlRequest, NewTabOrder};

use super::{TABS, not_in_this_build};
use crate::Environment;
use crate::arguments::{
    command_to_run, no_options, positionals, split_at_double_dash, tab_or_pane_id, worktree_id,
};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// The Swift helper's other `tabs` subcommands.
const LATER_SUBCOMMANDS: [&str; 11] = [
    "clear-status",
    "close",
    "find",
    "list",
    "move",
    "open-all-changes",
    "open-file",
    "rename",
    "resize",
    "show",
    "step",
];

pub(super) fn run_tabs(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    // Its `--` starts a command, not more words.
    if subcommand == "open" {
        let request = ControlRequest::NewTab {
            order: tab_order(rest)?,
        };
        return ask(&request, environment);
    }
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("select", [id]) => {
            no_options(&option_words, TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            ask(&ControlRequest::SelectTab { id }, environment)
        }
        (later, _) if LATER_SUBCOMMANDS.contains(&later) => {
            Err(not_in_this_build(&format!("{TABS} {later}")).into())
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new("tabs needs: open or select", TABS)
}

fn tab_order(arguments: &[String]) -> Result<NewTabOrder, UsageError> {
    let (head, command) = split_at_double_dash(arguments);
    let (words, option_words) = positionals(head);
    let [worktree] = words.as_slice() else {
        return Err(UsageError::new(
            "tabs open takes one WORKTREE_ID; a command goes after --",
            TABS,
        ));
    };
    let options = CommandOptions::parse(&option_words, &["agent", "prompt"], &[], TABS)?;
    Ok(NewTabOrder {
        worktree_id: worktree_id(worktree, TABS)?,
        agent_id: options.get("agent").map(str::to_owned),
        task: options.get("prompt").map(str::to_owned),
        command: command_to_run(command, &options, TABS)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_tab_order_takes_its_worktree_and_the_command_after_the_double_dash_whole() {
        let order = tab_order(&words(&["w-0123abcd", "--", "npm", "run", "--watch"])).unwrap();
        assert_eq!(order.worktree_id, "w-0123abcd");
        assert_eq!(order.command, Some(words(&["npm", "run", "--watch"])));
        assert_eq!(order.agent_id, None);
    }

    #[test]
    fn an_empty_command_or_an_agent_beside_one_is_a_usage_error() {
        for line in [
            &["w-0123abcd", "--"][..],
            &["w-0123abcd", "--agent", "claude", "--", "make"],
            &["main"],
            &[],
        ] {
            assert!(tab_order(&words(line)).is_err(), "{line:?}");
        }
    }
}
