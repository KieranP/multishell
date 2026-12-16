//! `ci send`: the CI page's Send.

use multishell_daemon::control::ControlRequest;

use super::CI;
use crate::Environment;
use crate::arguments::{positionals, tab_or_pane_id};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};
use crate::worktree_option::worktree_option;

pub(super) fn run_ci(arguments: &[String], environment: &Environment) -> Outcome {
    let subcommand = arguments.first().map(String::as_str);
    let (words, option_words) = positionals(arguments.get(1..).unwrap_or_default());
    if subcommand != Some("send") || !words.is_empty() {
        return Err(UsageError::new("ci needs: send", CI).into());
    }
    let options = CommandOptions::parse(&option_words, &["worktree", "to"], &[], CI)?;
    let to = options
        .get("to")
        .map(|id| tab_or_pane_id(id, CI))
        .transpose()?;
    let worktree = worktree_option(&options, to, CI, environment)?;
    ask(
        &ControlRequest::SendCiFailures { worktree, to },
        environment,
    )
}
