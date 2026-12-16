//! The checks on a pull request's head, and what holds its merge back. See
//! Docs/design/services/merge-path.md.

use serde::{Deserialize, Serialize};

use super::ci_run::CiRunStatus;
use super::pull_request::{PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState};
use super::readings::ServiceReadFailure;

/// A CI job, a status a bot posted or a scan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestCheck {
    pub name: String,
    /// Where the host groups checks.
    pub workflow: Option<String>,
    /// A skipped one reads as cancelled.
    pub status: CiRunStatus,
    /// By the base branch's rules, before a merge.
    pub is_required: bool,
    pub link: Option<String>,
    /// Never run, which a required check may be; one stopped once started
    /// holds a merge back as a failure does.
    pub is_skipped: bool,
    /// Whether its host's tool can read its log, another CI's being out of reach.
    pub has_log: bool,
}

impl PullRequestCheck {
    pub fn fails_as_required(&self) -> bool {
        let is_stopped = self.status == CiRunStatus::Cancelled && !self.is_skipped;
        self.is_required && (self.status == CiRunStatus::Failed || is_stopped)
    }

    /// One on hold waits on a person, perhaps for days.
    pub fn is_under_way(&self) -> bool {
        self.status == CiRunStatus::Running
    }
}

/// What the last reads of them said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestChecks {
    pub pull_request: u64,
    /// The head last asked about, answered or not.
    pub head_commit: String,
    /// In the host's order, kept through a failed read; `None` until one answers.
    pub checks: Option<Vec<PullRequestCheck>>,
    pub failure: Option<ServiceReadFailure>,
}

impl PullRequestChecks {
    /// An earlier head's say nothing of this one's.
    pub fn are_of(&self, pull_request: &PullRequest) -> bool {
        self.pull_request == pull_request.number && self.head_commit == pull_request.head_commit
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeBlocker {
    Draft,
    Conflicts,
    /// The host has not yet worked out whether it conflicts.
    ConflictsUnchecked,
    FailingChecks,
    ChangesRequested,
    ReviewRequired,
    PendingChecks,
    /// They are being read, or no read has answered.
    ChecksNotRead,
    BehindBase,
    BlockedByRules,
}

/// `checks` is `None` until a read answers: none read is not none failing.
pub fn merge_blockers(
    pull_request: &PullRequest,
    checks: Option<&[PullRequestCheck]>,
) -> Vec<MergeBlocker> {
    let listed = checks.unwrap_or_default();
    let is_pending = |it: &PullRequestCheck| it.is_required && it.is_under_way();
    let review = match pull_request.review {
        PullRequestReview::ChangesRequested => Some(MergeBlocker::ChangesRequested),
        PullRequestReview::Required => Some(MergeBlocker::ReviewRequired),
        PullRequestReview::Approved | PullRequestReview::NotRequired => None,
    };
    let blocker = pull_request.blocker;
    let where_held = |holds: bool, blocker| holds.then_some(blocker);
    let mut blockers: Vec<MergeBlocker> = [
        where_held(
            pull_request.state == PullRequestState::Draft,
            MergeBlocker::Draft,
        ),
        where_held(
            blocker == Some(PullRequestBlocker::Conflicts),
            MergeBlocker::Conflicts,
        ),
        where_held(
            !pull_request.has_conflict_answer,
            MergeBlocker::ConflictsUnchecked,
        ),
        where_held(
            listed.iter().any(PullRequestCheck::fails_as_required),
            MergeBlocker::FailingChecks,
        ),
        review,
        where_held(listed.iter().any(is_pending), MergeBlocker::PendingChecks),
        where_held(checks.is_none(), MergeBlocker::ChecksNotRead),
        where_held(
            blocker == Some(PullRequestBlocker::BehindBase),
            MergeBlocker::BehindBase,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The host's own word, only where nothing above accounts for it: a rule
    // this build does not read, such as signed commits.
    if blocker == Some(PullRequestBlocker::Blocked) && blockers.is_empty() {
        blockers.push(MergeBlocker::BlockedByRules);
    }
    blockers
}
