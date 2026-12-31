//! The shell a tab runs, and the lines the app hands it.

mod choice;
mod line;
mod quotes;
mod quoting;
mod words;

pub(crate) use choice::effective_shell_path;
pub use choice::{
    CUSTOM_SHELL_ID, EXTRA_SHELL_NAMES_TO_SEARCH, LOGIN_SHELL_ID, trimmed_custom_path,
};
pub(crate) use line::ShellLine;
pub(crate) use line::Substitution;
pub(crate) use quotes::{LineCharacter, QuoteReader};
pub use quoting::{any_shell_quoted, any_shell_quoted_line};
pub(crate) use words::split_words;
pub use words::{program_name, program_of};
