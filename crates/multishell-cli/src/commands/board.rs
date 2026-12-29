//! `board list`: the Agents Dashboard as it would draw now.

use multishell_daemon::control::ControlRequest;

use super::BOARD;
use crate::Environment;
use crate::control::ask;
use crate::outcome::Outcome;
use crate::usage::{misread_words, subcommand_of};

pub(super) fn run_board(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(BOARD, arguments)?;
    match (subcommand, rest) {
        ("list", []) => ask(&ControlRequest::ListBoard {}, environment),
        _ => Err(misread_words(BOARD, subcommand).into()),
    }
}
