//! The shell a tab runs, and the lines the app hands it.

mod choice;
mod line;
mod quoting;
mod words;

pub use choice::{
    CUSTOM_SHELL_ID, EXTRA_SHELL_NAMES_TO_SEARCH, LOGIN_SHELL_ID, effective_shell_path,
    trimmed_custom_path,
};
pub use line::ShellLine;
pub(crate) use line::Substitution;
pub use quoting::{any_shell_quoted, any_shell_quoted_line};
pub(crate) use words::split_words;
pub use words::{program_name, program_of};
