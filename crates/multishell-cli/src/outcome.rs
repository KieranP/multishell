//! How a command ends: done, or short of its work with what to say of it.

/// A line the helper cannot read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UsageError {
    pub(crate) message: String,
    pub(crate) forms_shown: FormsShown,
}

/// Which usage lines follow a usage error's message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormsShown {
    /// All of the typed command's, or a pointer to the overview for an unknown one.
    Command,
    /// Those of the typed command's subcommand alone.
    Subcommand,
    /// The message says where the help is itself.
    None,
}

impl UsageError {
    pub(crate) fn new(message: impl Into<String>) -> UsageError {
        UsageError {
            message: message.into(),
            forms_shown: FormsShown::Command,
        }
    }

    pub(crate) fn showing(self, forms_shown: FormsShown) -> UsageError {
        UsageError {
            forms_shown,
            ..self
        }
    }
}

/// A misread line exits 2, anything else is said and exits 1.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Usage(UsageError),
    Said(String),
}

impl From<UsageError> for Failure {
    fn from(error: UsageError) -> Failure {
        Failure::Usage(error)
    }
}

pub(crate) type Outcome = Result<(), Failure>;
