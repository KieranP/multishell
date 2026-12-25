//! `sidebar list`: the sidebar's rows as drawn.

use multishell_daemon::control::ControlRequest;

use crate::Environment;
use crate::control::ask;
use crate::outcome::{Outcome, UsageError};

pub(super) fn run_sidebar(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments {
        [verb] if verb == "list" => ask(&ControlRequest::ListSidebar {}, environment),
        _ => Err(UsageError::new("sidebar needs: list").into()),
    }
}
