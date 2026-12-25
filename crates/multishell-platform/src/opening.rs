//! Files, folders and addresses handed to the applications of this machine.

#[cfg(not(feature = "test-support"))]
use std::process::Command;

use crate::CommandFailure;

pub(crate) mod applications;
#[cfg(any(target_os = "linux", feature = "test-support"))]
pub(crate) mod browser;
pub(crate) mod default_application;
mod desktop_command;
#[cfg(any(target_os = "linux", test))]
mod desktop_entry;
pub(crate) mod text_editor;

/// Why nothing opened a file handed to whichever application the user has set for it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpenFailure {
    #[error("no application is set for it")]
    NoApplication,
    #[error(transparent)]
    Command(#[from] CommandFailure),
}

/// What a command that ends once it has handed a file over printed. Blocking.
#[cfg(not(feature = "test-support"))]
fn run_opener(command: &mut Command) -> Result<String, CommandFailure> {
    let output = command.output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(CommandFailure::of_ended(output.status.code(), &said))
}
