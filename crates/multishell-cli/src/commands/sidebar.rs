//! `sidebar list`: the sidebar's rows as drawn.

use multishell_daemon::control::ControlRequest;

use super::SIDEBAR;
use crate::Environment;
use crate::control::ask;
use crate::outcome::Outcome;
use crate::usage::{misread_words, subcommand_of};

pub(super) fn run_sidebar(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(SIDEBAR, arguments)?;
    match (subcommand, rest) {
        ("list", []) => ask(&ControlRequest::ListSidebar {}, environment),
        _ => Err(misread_words(SIDEBAR, subcommand).into()),
    }
}
