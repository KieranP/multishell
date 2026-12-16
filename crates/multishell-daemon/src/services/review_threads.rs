//! A pull request's unresolved review threads. See
//! Docs/design/services/send-feedback.md.

use serde::{Deserialize, Serialize};

use super::readings::ServiceReadFailure;

/// A comment on the diff nobody has resolved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewThread {
    pub path: String,
    /// In the head's file; `None` for a comment on the whole file, or an
    /// outdated one, whose lines the head has moved past.
    pub line: Option<u64>,
    pub original_line: Option<u64>,
    pub is_outdated: bool,
    /// Who started it; `None` for a deleted account.
    pub author: Option<String>,
    /// Its first comment as the host renders it, the markup gone.
    pub text: String,
    /// Its first comment's page.
    pub url: Option<String>,
}

/// What the last reads of them said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewThreads {
    pub pull_request: u64,
    /// Oldest first, kept through a failed read; `None` until one answers.
    pub threads: Option<Vec<ReviewThread>>,
    pub failure: Option<ServiceReadFailure>,
}
