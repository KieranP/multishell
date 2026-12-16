//! A pull request's unresolved review threads. See
//! Docs/design/services/send-feedback.md.

use serde::{Deserialize, Serialize};

use super::readings::ServiceReadFailure;

/// A comment on the diff nobody has resolved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewThread {
    /// The host's own name for it.
    pub id: String,
    pub path: String,
    /// In the head's file; `None` for a comment on the whole file, or an
    /// outdated one, whose lines the head has moved past.
    pub line: Option<u64>,
    pub original_line: Option<u64>,
    pub is_outdated: bool,
    /// The diff its first comment was written on, ending at its line; empty for
    /// a comment on the whole file.
    pub diff_hunk: String,
    /// Its first comment as the host renders it, the markup gone, for a page.
    pub text: String,
    pub first: ThreadComment,
    /// Oldest first.
    pub replies: Vec<ThreadComment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadComment {
    pub id: String,
    /// `None` for a deleted account.
    pub author: Option<String>,
    /// As written, markdown and all, for an agent.
    pub body: String,
    pub url: Option<String>,
}

impl ReviewThread {
    /// Oldest first.
    pub fn comments(&self) -> impl Iterator<Item = &ThreadComment> {
        std::iter::once(&self.first).chain(&self.replies)
    }

    /// `src/a.rs:12`, the line it was made on where the head has moved past it,
    /// or the path alone for a comment on the whole file.
    pub fn place(&self) -> String {
        let line = match self.is_outdated {
            true => self.original_line,
            false => self.line,
        };
        match line {
            Some(line) => format!("{}:{line}", self.path),
            None => self.path.clone(),
        }
    }
}

/// What the last reads of them said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewThreads {
    pub pull_request: u64,
    /// Oldest first, kept through a failed read; `None` until one answers.
    pub threads: Option<Vec<ReviewThread>>,
    pub failure: Option<ServiceReadFailure>,
}
