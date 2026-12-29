//! Why git did not do what it was asked, as it crosses to the app.

use std::ffi::OsStr;
use std::io;

use multishell_core::shared::system_words::system_words;
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::ProgramOutput;
use serde::{Deserialize, Serialize};

/// Reads as git's own words: its errors, else its output, else the command it failed at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum GitRefusal {
    #[error("{}", words_or_command(said, arguments))]
    Ended {
        arguments: Vec<String>,
        /// Empty where git printed nothing.
        said: String,
        exit: ProgramExit,
    },
    /// It did not start, or no answer could be made of what it printed.
    #[error("{0}")]
    Unanswered(String),
}

impl GitRefusal {
    pub fn of(output: &ProgramOutput, arguments: &[impl AsRef<OsStr>]) -> GitRefusal {
        GitRefusal::Ended {
            arguments: arguments
                .iter()
                .map(|it| it.as_ref().to_string_lossy().into_owned())
                .collect(),
            said: output.said().unwrap_or_default(),
            exit: output.exit,
        }
    }

    pub(crate) fn of_run_error(error: io::Error) -> GitRefusal {
        GitRefusal::Unanswered(format!("git could not be run: {}", system_words(&error)))
    }
}

fn words_or_command(said: &str, arguments: &[String]) -> String {
    match said {
        "" => format!("git {} failed", arguments.join(" ")),
        said => said.to_owned(),
    }
}
