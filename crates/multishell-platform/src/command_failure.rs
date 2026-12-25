//! Why a command of the system's did not do what it was run for.

use std::io;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandFailure {
    /// In its own words.
    #[error("{0}")]
    Said(String),
    #[error("not started: {}", io::Error::from_raw_os_error(*.0))]
    NotStarted(i32),
    /// It said nothing. `None` is one a signal ended.
    #[error("ended with {}", .0.map_or("a signal".to_owned(), |code| format!("status {code}")))]
    Ended(Option<i32>),
}

impl CommandFailure {
    pub(super) fn of_ended(code: Option<i32>, said: &str) -> CommandFailure {
        match said.trim() {
            "" => CommandFailure::Ended(code),
            said => CommandFailure::Said(said.to_owned()),
        }
    }
}

impl From<io::Error> for CommandFailure {
    fn from(error: io::Error) -> CommandFailure {
        match error.raw_os_error() {
            Some(errno) => CommandFailure::NotStarted(errno),
            None => CommandFailure::Said(error.to_string()),
        }
    }
}
