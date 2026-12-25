//! `board list`: the Agents Dashboard as it would draw now.

use multishell_daemon::control::ControlRequest;

use crate::Environment;
use crate::control::ask;
use crate::outcome::{Outcome, UsageError};

pub(super) fn run_board(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments {
        [list] if list == "list" => ask(&ControlRequest::ListBoard {}, environment),
        _ => Err(UsageError::new("board needs: list").into()),
    }
}
