//! `pr send`: the pull request page's Send.

use multishell_daemon::control::ControlRequest;

use super::PR;
use crate::Environment;
use crate::arguments::{positionals, tab_or_pane_id};
use crate::command_options::CommandOptions;
use crate::control::ask_without_timeout;
use crate::usage_error::{Outcome, UsageError};
use crate::worktree_option::worktree_option;

pub(super) fn run_pr(arguments: &[String], environment: &Environment) -> Outcome {
    let subcommand = arguments.first().map(String::as_str);
    let (words, option_words) = positionals(arguments.get(1..).unwrap_or_default());
    if subcommand != Some("send") || !words.is_empty() {
        return Err(UsageError::new("pr needs: send", PR).into());
    }
    let options = CommandOptions::parse(
        &option_words,
        &["worktree", "to"],
        &["checks", "threads"],
        PR,
    )?;
    let to = options
        .get("to")
        .map(|id| tab_or_pane_id(id, PR))
        .transpose()?;
    let is_one_kind = options.has("checks") != options.has("threads");
    let request = ControlRequest::SendPullRequestFeedback {
        worktree: worktree_option(&options, to, PR, environment)?,
        to,
        includes_checks: !is_one_kind || options.has("checks"),
        includes_threads: !is_one_kind || options.has("threads"),
    };
    // The answer waits on every checked check's log.
    ask_without_timeout(&request, environment)
}
