//! `pr send`: the pull request page's Send.

use multishell_daemon::control::ControlRequest;

use crate::Environment;
use crate::arguments::positionals;
use crate::command_options::CommandOptions;
use crate::control::ask_without_timeout;
use crate::outcome::{Outcome, UsageError};
use crate::worktree_option::worktree_option;

pub(super) fn run_pr(arguments: &[String], environment: &Environment) -> Outcome {
    let needs_send = || UsageError::new("pr needs: send");
    let (subcommand, rest) = arguments.split_first().ok_or_else(needs_send)?;
    let (words, option_words) = positionals(rest);
    if subcommand != "send" || !words.is_empty() {
        return Err(needs_send().into());
    }
    let options =
        CommandOptions::parse(&option_words, &["worktree", "to"], &["checks", "threads"])?;
    let to = options.tab_or_pane_id("to")?;
    let is_one_kind = options.has("checks") != options.has("threads");
    let request = ControlRequest::SendPullRequestFeedback {
        worktree: worktree_option(&options, to, environment)?,
        to,
        includes_checks: !is_one_kind || options.has("checks"),
        includes_threads: !is_one_kind || options.has("threads"),
    };
    // The answer waits on every checked check's log.
    ask_without_timeout(&request, environment)
}
