//! `ci send`: the CI page's Send.

use multishell_daemon::control::ControlRequest;

use crate::Environment;
use crate::arguments::positionals;
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::outcome::{Outcome, UsageError};
use crate::worktree_option::worktree_option;

pub(super) fn run_ci(arguments: &[String], environment: &Environment) -> Outcome {
    let needs_send = || UsageError::new("ci needs: send");
    let (subcommand, rest) = arguments.split_first().ok_or_else(needs_send)?;
    let (words, option_words) = positionals(rest);
    if subcommand != "send" || !words.is_empty() {
        return Err(needs_send().into());
    }
    let options = CommandOptions::parse(&option_words, &["worktree", "to"], &[])?;
    let to = options.tab_or_pane_id("to")?;
    let worktree = worktree_option(&options, to, environment)?;
    ask(
        &ControlRequest::SendCiFailures { worktree, to },
        environment,
    )
}
