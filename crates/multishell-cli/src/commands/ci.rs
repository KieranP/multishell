//! `ci send`: the CI page's Send.

use multishell_daemon::control::ControlRequest;

use super::CI;
use super::send_order::{SendOrder, send_order};
use crate::Environment;
use crate::control::ask;
use crate::outcome::Outcome;

pub(super) fn run_ci(arguments: &[String], environment: &Environment) -> Outcome {
    let SendOrder { to, worktree, .. } = send_order(CI, &[], arguments, environment)?;
    ask(
        &ControlRequest::SendCiFailures { worktree, to },
        environment,
    )
}
