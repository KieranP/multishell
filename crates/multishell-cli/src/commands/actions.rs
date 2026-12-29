//! `actions`: a worktree's project actions, listed and run.

use multishell_daemon::control::ControlRequest;

use super::ACTIONS;
use crate::Environment;
use crate::arguments::{no_options, positionals, worktree_id};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::outcome::Outcome;
use crate::usage::{misread_words, subcommand_of};

pub(super) fn run_actions(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(ACTIONS, arguments)?;
    let (words, option_words) = positionals(rest);
    match (subcommand, words.as_slice()) {
        ("list", [worktree]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(worktree)?;
            ask(&ControlRequest::ListActions { worktree }, environment)
        }
        ("run", [worktree, name]) => {
            let options = CommandOptions::parse(&option_words, &[], &["restart", "force"])?;
            let request = ControlRequest::RunAction {
                worktree: worktree_id(worktree)?,
                name: name.clone(),
                restart: options.has("restart"),
                force: options.has("force"),
            };
            ask(&request, environment)
        }
        _ => Err(misread_words(ACTIONS, subcommand).into()),
    }
}
