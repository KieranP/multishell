//! How a pull request may be merged and what is sent to merge it. See
//! docs/design/services/create-and-merge.md.

use std::collections::HashMap;

use super::readings::ServiceReadFailure;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeMessage {
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeOptions {
    /// What the repository allows, never empty.
    pub methods: Vec<MergeMethod>,
    pub default_method: MergeMethod,
    /// GitHub's own for each method that writes one.
    pub messages: HashMap<MergeMethod, MergeMessage>,
    pub allows_auto_merge: bool,
    pub viewer_may_merge: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestMerge {
    pub method: MergeMethod,
    /// `None` where each commit lands with its own.
    pub message: Option<MergeMessage>,
    /// The only head GitHub may merge.
    pub head_commit: String,
    pub waits_for_checks: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullRequestWrite {
    Merge(PullRequestMerge),
    CancelAutoMerge,
}

/// Numbered as `ProjectServices::writes_read_through` counts them.
pub type WriteNumber = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullRequestWriteEnd {
    Accepted(WriteNumber),
    /// With everything the tool said, empty where that was nothing, and its exit status.
    Refused {
        said: String,
        status: i32,
    },
    /// No tool was run.
    NotSent(ServiceReadFailure),
    /// Sent, and no answer came: GitHub may have done it.
    Unanswered(WriteNumber),
    /// Not sent, an earlier one of the same pull request having no answer yet.
    AlreadyUnderWay,
}
