//! `board list`: the Agents Dashboard as it would draw now.

use multishell_daemon::control::ControlRequest;

use super::BOARD;
use crate::Environment;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_board(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments {
        [list] if list == "list" => ask(&ControlRequest::ListBoard {}, environment),
        _ => Err(UsageError::new("board needs: list", BOARD).into()),
    }
}
