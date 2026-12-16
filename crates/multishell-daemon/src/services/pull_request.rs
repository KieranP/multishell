//! A pull request as a host lists it.

use serde::{Deserialize, Serialize};

use super::remote_repository::RemoteRepository;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestState {
    Open,
    Draft,
    Merged,
    Closed,
}

impl PullRequestState {
    /// Merged and closed ones stop moving by themselves.
    pub(super) fn is_settled(self) -> bool {
        matches!(self, PullRequestState::Merged | PullRequestState::Closed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestReview {
    Approved,
    ChangesRequested,
    Required,
    NotRequired,
}

/// What keeps the host from merging it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestBlocker {
    Conflicts,
    BehindBase,
    /// A rule of the base branch: a review or a check it requires.
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: PullRequestState,
    pub review: PullRequestReview,
    pub blocker: Option<PullRequestBlocker>,
    /// The host has worked out whether it conflicts, which it does lazily.
    pub has_conflict_answer: bool,
    pub auto_merges_when_ready: bool,
    pub is_ready_to_merge: bool,
    pub head_branch: String,
    pub head_commit: String,
    pub head_repository: RemoteRepository,
    pub base_branch: String,
    /// Seconds since the epoch.
    pub updated_at: u64,
}

impl PullRequest {
    /// Headed in one of the repositories a remote pushes to, so a fork's branch
    /// of the same name is not taken for this one.
    pub(super) fn is_headed_in(&self, repositories: &[RemoteRepository]) -> bool {
        self.head_repository.is_among(repositories)
    }

    /// The same, any head counting where the remote's URL names no repository.
    pub(super) fn is_headed_where_known(&self, repositories: &[RemoteRepository]) -> bool {
        repositories.is_empty() || self.is_headed_in(repositories)
    }
}
