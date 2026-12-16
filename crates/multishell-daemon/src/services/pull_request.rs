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
    pub(crate) const ALL: [PullRequestState; 4] = [
        PullRequestState::Open,
        PullRequestState::Draft,
        PullRequestState::Merged,
        PullRequestState::Closed,
    ];

    /// As `worktrees show` prints it.
    pub fn word(self) -> &'static str {
        match self {
            PullRequestState::Open => "open",
            PullRequestState::Draft => "draft",
            PullRequestState::Merged => "merged",
            PullRequestState::Closed => "closed",
        }
    }

    /// Merged and closed ones stop moving by themselves.
    pub fn is_settled(self) -> bool {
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

impl PullRequestReview {
    pub(crate) const ALL: [PullRequestReview; 4] = [
        PullRequestReview::Approved,
        PullRequestReview::ChangesRequested,
        PullRequestReview::Required,
        PullRequestReview::NotRequired,
    ];

    /// As `worktrees show` prints it.
    pub fn word(self) -> &'static str {
        match self {
            PullRequestReview::Approved => "approved",
            PullRequestReview::ChangesRequested => "changes-requested",
            PullRequestReview::Required => "required",
            PullRequestReview::NotRequired => "not-required",
        }
    }
}

/// What keeps the host from merging it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestBlocker {
    Conflicts,
    BehindBase,
    /// A rule of the base branch: a review or a check it requires.
    Blocked,
}

impl PullRequestBlocker {
    pub(crate) const ALL: [PullRequestBlocker; 3] = [
        PullRequestBlocker::Conflicts,
        PullRequestBlocker::BehindBase,
        PullRequestBlocker::Blocked,
    ];

    /// As `worktrees show` prints it.
    pub fn word(self) -> &'static str {
        match self {
            PullRequestBlocker::Conflicts => "conflicts",
            PullRequestBlocker::BehindBase => "behind-base",
            PullRequestBlocker::Blocked => "blocked",
        }
    }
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
