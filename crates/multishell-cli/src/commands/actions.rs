//! `actions`: a worktree's project actions, listed and run.

use multishell_daemon::control::ControlRequest;

use super::ACTIONS;
use crate::Environment;
use crate::arguments::{no_options, positionals, worktree_id};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

const RESTART_OPTION: &str = "restart";
const FORCE_OPTION: &str = "force";

pub(super) fn run_actions(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("list", [worktree]) => {
            no_options(&option_words, ACTIONS)?;
            let worktree = worktree_id(worktree, ACTIONS)?;
            ask(&ControlRequest::ListActions { worktree }, environment)
        }
        ("run", [worktree, name]) => {
            let flags = [RESTART_OPTION, FORCE_OPTION];
            let options = CommandOptions::parse(&option_words, &[], &flags, ACTIONS)?;
            let request = ControlRequest::RunAction {
                worktree: worktree_id(worktree, ACTIONS)?,
                name: name.clone(),
                restart: options.has(RESTART_OPTION),
                force: options.has(FORCE_OPTION),
            };
            ask(&request, environment)
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "actions needs: list WORKTREE_ID, or run WORKTREE_ID NAME",
        ACTIONS,
    )
}
