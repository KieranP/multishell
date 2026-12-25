//! The checks on a pull request's head, and what holds its merge back. See
//! docs/design/services/merge-path.md.

use super::ci_run::CiRunStatus;
use super::pull_request::{PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState};
use super::readings::LastRead;

/// A CI job, a status a bot posted or a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestCheck {
    pub name: String,
    /// The Actions workflow it runs in.
    pub workflow: Option<String>,
    /// A skipped one reads as cancelled.
    pub status: CiRunStatus,
    /// By the base branch's rules, before a merge.
    pub is_required: bool,
    pub link: Option<String>,
    /// Never run, which a required check may be; one stopped once started
    /// holds a merge back as a failure does.
    pub is_skipped: bool,
    /// Whether `gh` can read its log, another CI's being out of reach.
    pub has_log: bool,
}

impl PullRequestCheck {
    pub fn fails_as_required(&self) -> bool {
        let is_stopped = self.status == CiRunStatus::Cancelled && !self.is_skipped;
        self.is_required && (self.status == CiRunStatus::Failed || is_stopped)
    }

    pub fn is_awaited_as_required(&self) -> bool {
        self.is_required && self.is_under_way()
    }

    /// One on hold waits on a person, perhaps for days.
    pub fn is_under_way(&self) -> bool {
        self.status == CiRunStatus::Running
    }
}

/// What the last reads of them said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestChecks {
    pub pull_request: u64,
    /// The head last asked about, answered or not.
    pub head_commit: String,
    /// In GitHub's order.
    pub checks: LastRead<Vec<PullRequestCheck>>,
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
    /// GitHub has not yet worked out whether it conflicts.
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
        where_held(
            listed.iter().any(PullRequestCheck::is_awaited_as_required),
            MergeBlocker::PendingChecks,
        ),
        where_held(checks.is_none(), MergeBlocker::ChecksNotRead),
        where_held(
            blocker == Some(PullRequestBlocker::BehindBase),
            MergeBlocker::BehindBase,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    // GitHub's own word, only where nothing above accounts for it: a rule
    // this build does not read, such as signed commits.
    if blocker == Some(PullRequestBlocker::Blocked) && blockers.is_empty() {
        blockers.push(MergeBlocker::BlockedByRules);
    }
    blockers
}

#[cfg(test)]
mod tests {
    use super::MergeBlocker::*;
    use super::*;
    use crate::branch_matching::tests::pull_request;

    fn check(status: CiRunStatus, is_required: bool) -> PullRequestCheck {
        PullRequestCheck {
            name: "build".to_owned(),
            workflow: None,
            status,
            is_required,
            link: None,
            is_skipped: false,
            has_log: true,
        }
    }

    fn open() -> PullRequest {
        pull_request(7, "me", PullRequestState::Open)
    }

    #[test]
    fn conflicts_a_required_check_failing_or_running_and_a_review_each_hold_a_merge_back() {
        let shown = PullRequest {
            review: PullRequestReview::Required,
            blocker: Some(PullRequestBlocker::Conflicts),
            ..open()
        };
        let checks = [
            check(CiRunStatus::Running, true),
            check(CiRunStatus::Failed, true),
        ];

        assert_eq!(
            merge_blockers(&shown, Some(&checks)),
            [Conflicts, FailingChecks, ReviewRequired, PendingChecks]
        );
    }

    #[test]
    fn an_approved_one_is_held_back_by_no_check_that_passed_or_that_nobody_requires() {
        let approved = PullRequest {
            review: PullRequestReview::Approved,
            ..open()
        };
        let checks = [
            check(CiRunStatus::Passed, true),
            check(CiRunStatus::Failed, false),
            check(CiRunStatus::Running, false),
        ];

        assert_eq!(merge_blockers(&approved, Some(&checks)), []);
    }

    #[test]
    fn what_is_not_known_yet_holds_a_merge_back_as_a_draft_does() {
        let unanswered = PullRequest {
            has_conflict_answer: false,
            ..open()
        };
        let draft = pull_request(7, "me", PullRequestState::Draft);

        assert_eq!(merge_blockers(&open(), None), [ChecksNotRead]);
        assert_eq!(merge_blockers(&unanswered, Some(&[])), [ConflictsUnchecked]);
        assert_eq!(merge_blockers(&draft, Some(&[])), [Draft]);
    }

    #[test]
    fn the_hosts_own_block_is_said_only_where_nothing_else_accounts_for_it() {
        let blocked = PullRequest {
            blocker: Some(PullRequestBlocker::Blocked),
            ..open()
        };
        let unreviewed = PullRequest {
            review: PullRequestReview::Required,
            ..blocked.clone()
        };

        assert_eq!(merge_blockers(&blocked, Some(&[])), [BlockedByRules]);
        assert_eq!(merge_blockers(&unreviewed, Some(&[])), [ReviewRequired]);
    }
}
