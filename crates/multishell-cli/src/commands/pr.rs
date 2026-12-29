//! `pr send`: the pull request page's Send.

use multishell_daemon::control::ControlRequest;

use super::PR;
use super::send_order::{SendOrder, send_order};
use crate::Environment;
use crate::control::ask_without_timeout;
use crate::outcome::Outcome;

pub(super) fn run_pr(arguments: &[String], environment: &Environment) -> Outcome {
    let SendOrder {
        options,
        to,
        worktree,
    } = send_order(PR, &["checks", "threads"], arguments, environment)?;
    let is_one_kind = options.has("checks") != options.has("threads");
    let request = ControlRequest::SendPullRequestFeedback {
        worktree,
        to,
        includes_checks: !is_one_kind || options.has("checks"),
        includes_threads: !is_one_kind || options.has("threads"),
    };
    // The answer waits on every checked check's log.
    ask_without_timeout(&request, environment)
}
