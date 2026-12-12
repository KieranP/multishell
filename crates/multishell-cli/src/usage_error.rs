//! A line the helper cannot read, which exits 2 with the command's forms.

/// `topic` is the command whose forms follow the message; `None` points at
/// the overview.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UsageError {
    pub(crate) message: String,
    pub(crate) topic: Option<&'static str>,
}

impl UsageError {
    pub(crate) fn new(message: impl Into<String>, topic: &'static str) -> UsageError {
        UsageError {
            message: message.into(),
            topic: Some(topic),
        }
    }

    pub(crate) fn without_topic(message: impl Into<String>) -> UsageError {
        UsageError {
            message: message.into(),
            topic: None,
        }
    }
}

/// How a command ends short of its work: a misread line exits 2, anything
/// else is said and exits 1.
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

/// A command's exit status, or why it stopped.
pub(crate) type Outcome = Result<i32, Failure>;
