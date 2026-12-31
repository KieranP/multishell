//! The steps a pull request goes through to its merge, in the order its page
//! draws them, and where they end. See docs/design/services/merge-path.md.

mod wording;

use gpui::App;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_services::{
    CiRunStatus, MergeBlocker, PullRequest, PullRequestBlocker, PullRequestCheck,
    PullRequestReview, PullRequestState, ReviewThread, merge_blockers,
};

use super::merging::sent_merge;
use super::page_readings::{checks_of, threads_of};
use super::pending_merge::SentMerge;
use super::wording::failure_text;
pub(crate) use wording::{check_name, spoken_check};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergeAction {
    CancelAutoMerge,
    Merge,
    /// Only machines hold it back: running required checks, or conflicts the
    /// host has not looked for yet.
    MergeWhenReady,
}

impl MergeAction {
    /// Merge only where nothing holds it back, whatever the host's own CLEAN says.
    pub(super) fn of(pull_request: &PullRequest, blockers: &[MergeBlocker]) -> Option<MergeAction> {
        if pull_request.state != PullRequestState::Open {
            return None;
        }
        if pull_request.auto_merges_when_ready {
            return Some(MergeAction::CancelAutoMerge);
        }
        if blockers.is_empty() {
            return Some(MergeAction::Merge);
        }
        use MergeBlocker::{ConflictsUnchecked, PendingChecks};
        blockers
            .iter()
            .all(|it| matches!(it, PendingChecks | ConflictsUnchecked))
            .then_some(MergeAction::MergeWhenReady)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergeStepKind {
    Draft,
    Conflicts,
    BehindBase,
    Checks,
    /// Being read, or the read failed with none read before it.
    ChecksNotRead,
    Review,
    /// Unresolved threads where no review step lists them.
    Comments,
    BlockedByRules,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MergeStep {
    pub(crate) kind: MergeStepKind,
    pub(crate) status: CiRunStatus,
}

impl MergeStep {
    /// A conflict wears a warning rather than a failed check's cross.
    pub(super) fn warns_of_conflicts(self) -> bool {
        self.kind == MergeStepKind::Conflicts && self.status == CiRunStatus::Failed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergePathEnd {
    Closed,
    Merged {
        is_outgrown: bool,
    },
    Offers(MergeAction),
    /// Nothing is offered until the list shows what became of it.
    Sent(SentMerge),
    /// Nothing is left but the app's own read of the checks.
    WaitsOnChecksRead,
    WaitsOnSteps(usize),
}

pub(crate) struct MergePath<'a> {
    pub(super) pull_request: &'a PullRequest,
    pub(crate) steps: Vec<MergeStep>,
    /// In the host's order; `None` until a read answers.
    pub(crate) checks: Option<&'a [PullRequestCheck]>,
    /// The unresolved ones.
    pub(crate) threads: &'a [ReviewThread],
    /// Why the checks' last read failed.
    checks_problem: Option<String>,
    pub(crate) end: MergePathEnd,
}

pub(crate) fn merge_path<'a>(
    pull_request: &'a PullRequest,
    worktree: &Worktree,
    is_outgrown: bool,
    cx: &'a App,
) -> MergePath<'a> {
    let checks = checks_of(pull_request, worktree, cx);
    let threads = threads_of(pull_request, worktree, cx);
    let failure = checks.and_then(|it| it.checks.failure.as_ref());
    MergePath::new(
        pull_request,
        checks.and_then(|it| it.checks.answer.as_deref()),
        failure.map(|it| failure_text(it, ServiceIntegration::GitHub)),
        threads
            .and_then(|it| it.threads.answer.as_deref())
            .unwrap_or_default(),
        is_outgrown,
        sent_merge(worktree, &pull_request.url, cx),
    )
}

impl<'a> MergePath<'a> {
    fn new(
        pull_request: &'a PullRequest,
        checks: Option<&'a [PullRequestCheck]>,
        checks_problem: Option<String>,
        threads: &'a [ReviewThread],
        is_outgrown: bool,
        sent: Option<SentMerge>,
    ) -> MergePath<'a> {
        let blockers = merge_blockers(pull_request, checks);
        let steps = steps(pull_request, &blockers, checks, !threads.is_empty());
        let end = match pull_request.state {
            PullRequestState::Closed => MergePathEnd::Closed,
            PullRequestState::Merged => MergePathEnd::Merged { is_outgrown },
            PullRequestState::Draft | PullRequestState::Open => {
                match (sent, MergeAction::of(pull_request, &blockers)) {
                    (Some(answer), _) => MergePathEnd::Sent(answer),
                    (None, Some(action)) => MergePathEnd::Offers(action),
                    (None, None) if waits_on_checks_read(&blockers) => {
                        MergePathEnd::WaitsOnChecksRead
                    }
                    (None, None) => MergePathEnd::WaitsOnSteps(steps_left(&steps)),
                }
            }
        };
        MergePath {
            pull_request,
            steps,
            checks,
            threads,
            checks_problem,
            end,
        }
    }

    /// A path has a Comments step only where it has no review.
    pub(crate) fn lists_threads(&self, step: MergeStep) -> bool {
        let is_about_review = matches!(step.kind, MergeStepKind::Review | MergeStepKind::Comments);
        is_about_review && !self.threads.is_empty()
    }
}

/// The checks not read, beside conflicts not looked for at most: nothing says
/// yet whether to wait.
pub(super) fn waits_on_checks_read(blockers: &[MergeBlocker]) -> bool {
    use MergeBlocker::{ChecksNotRead, ConflictsUnchecked};
    blockers.contains(&ChecksNotRead)
        && blockers
            .iter()
            .all(|it| matches!(it, ChecksNotRead | ConflictsUnchecked))
}

/// A thread holds no merge back.
fn steps_left(steps: &[MergeStep]) -> usize {
    steps
        .iter()
        .filter(|it| it.status != CiRunStatus::Passed && it.kind != MergeStepKind::Comments)
        .count()
}

fn steps(
    pull_request: &PullRequest,
    blockers: &[MergeBlocker],
    checks: Option<&[PullRequestCheck]>,
    has_threads: bool,
) -> Vec<MergeStep> {
    use CiRunStatus::{Failed, OnHold, Running, Unknown};
    use MergeStepKind::{
        BehindBase, BlockedByRules, Checks, ChecksNotRead, Comments, Conflicts, Draft, Review,
    };
    // GitHub still answers a settled one BLOCKED or BEHIND, and its conflicts
    // UNKNOWN for good.
    let is_open = !pull_request.state.is_settled();
    let held_by = |blocker| is_open && blockers.contains(&blocker);
    let step = |kind, status| Some(MergeStep { kind, status });
    let where_held = |blocker, kind| {
        held_by(blocker).then_some(MergeStep {
            kind,
            status: Failed,
        })
    };
    let draft = match pull_request.state {
        PullRequestState::Draft => step(Draft, OnHold),
        _ => None,
    };
    let checks = match checks {
        None => step(ChecksNotRead, Running),
        Some([]) => None,
        Some(checks) => step(Checks, checks_status(checks)),
    };
    let review = match review_status(pull_request) {
        Some(status) => step(Review, status),
        None if has_threads => step(Comments, Unknown),
        None => None,
    };
    [
        draft,
        is_open.then(|| MergeStep {
            kind: Conflicts,
            status: conflicts_status(pull_request),
        }),
        where_held(MergeBlocker::BehindBase, BehindBase),
        checks,
        review,
        where_held(MergeBlocker::BlockedByRules, BlockedByRules),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn conflicts_status(pull_request: &PullRequest) -> CiRunStatus {
    if pull_request.blocker == Some(PullRequestBlocker::Conflicts) {
        CiRunStatus::Failed
    } else if pull_request.has_conflict_answer {
        CiRunStatus::Passed
    } else {
        CiRunStatus::Running
    }
}

/// Only a required check holds a merge back.
fn checks_status(checks: &[PullRequestCheck]) -> CiRunStatus {
    if checks.iter().any(PullRequestCheck::fails_as_required) {
        CiRunStatus::Failed
    } else if checks.iter().any(PullRequestCheck::is_awaited_as_required) {
        CiRunStatus::Running
    } else {
        CiRunStatus::Passed
    }
}

/// A settled one waits on nobody; an approval it merged with is still news.
fn review_status(pull_request: &PullRequest) -> Option<CiRunStatus> {
    let waits = !pull_request.state.is_settled();
    match pull_request.review {
        PullRequestReview::Approved => Some(CiRunStatus::Passed),
        PullRequestReview::ChangesRequested => waits.then_some(CiRunStatus::Failed),
        PullRequestReview::Required => waits.then_some(CiRunStatus::OnHold),
        PullRequestReview::NotRequired => None,
    }
}

#[cfg(test)]
mod tests {
    use CiRunStatus::{Cancelled, Failed, OnHold, Passed, Running, Unknown};
    use MergeStepKind::{
        BehindBase, BlockedByRules, Checks, ChecksNotRead, Comments, Conflicts, Draft, Review,
    };

    use super::super::samples::{check, pull_request, review_thread};
    use super::*;

    fn steps_of(path: &MergePath<'_>) -> Vec<(MergeStepKind, CiRunStatus)> {
        path.steps.iter().map(|it| (it.kind, it.status)).collect()
    }

    #[test]
    fn an_open_one_with_everything_passed_offers_merge() {
        let shown = PullRequest {
            review: PullRequestReview::Approved,
            ..pull_request(7, PullRequestState::Open)
        };
        let checks = [check("build", Passed, true), check("lint", Failed, false)];
        let path = MergePath::new(&shown, Some(&checks), None, &[], false, None);

        assert_eq!(
            steps_of(&path),
            [(Conflicts, Passed), (Checks, Passed), (Review, Passed)]
        );
        assert_eq!(path.end, MergePathEnd::Offers(MergeAction::Merge));
    }

    #[test]
    fn every_step_not_passed_is_left_to_clear_but_the_comments() {
        let shown = PullRequest {
            blocker: Some(PullRequestBlocker::BehindBase),
            has_conflict_answer: false,
            ..pull_request(7, PullRequestState::Draft)
        };
        let checks = [check("build", Failed, true)];
        let threads = [review_thread("a.rs")];
        let path = MergePath::new(&shown, Some(&checks), None, &threads, false, None);

        assert_eq!(
            steps_of(&path),
            [
                (Draft, OnHold),
                (Conflicts, Running),
                (BehindBase, Failed),
                (Checks, Failed),
                (Comments, Unknown),
            ]
        );
        assert_eq!(path.end, MergePathEnd::WaitsOnSteps(4));
    }

    #[test]
    fn a_rule_is_a_step_only_where_nothing_else_accounts_for_the_hosts_blocked() {
        let blocked = |checks: &[PullRequestCheck]| {
            let shown = PullRequest {
                blocker: Some(PullRequestBlocker::Blocked),
                ..pull_request(7, PullRequestState::Open)
            };
            let path = MergePath::new(&shown, Some(checks), None, &[], false, None);
            path.steps.last().copied().unwrap()
        };

        assert_eq!(blocked(&[]).kind, BlockedByRules);
        assert_eq!(blocked(&[check("build", Running, true)]).kind, Checks);
    }

    #[test]
    fn it_offers_to_wait_only_where_machines_alone_hold_it_back() {
        let end = |change: fn(&mut PullRequest), checks: Option<&[PullRequestCheck]>| {
            let mut shown = pull_request(7, PullRequestState::Open);
            change(&mut shown);
            MergePath::new(&shown, checks, None, &[], false, None).end
        };
        let running = [check("build", Running, true)];
        let when_ready = MergePathEnd::Offers(MergeAction::MergeWhenReady);

        assert_eq!(end(|_| {}, Some(&running)), when_ready);
        assert_eq!(
            end(|it| it.has_conflict_answer = false, Some(&[])),
            when_ready
        );
        assert_eq!(
            end(|it| it.auto_merges_when_ready = true, Some(&running)),
            MergePathEnd::Offers(MergeAction::CancelAutoMerge)
        );
        assert_eq!(end(|_| {}, None), MergePathEnd::WaitsOnChecksRead);
        assert_eq!(
            end(|it| it.review = PullRequestReview::Required, None),
            MergePathEnd::WaitsOnSteps(2)
        );
    }

    #[test]
    fn what_holds_a_merge_back_is_never_outvoted_by_github_calling_it_ready() {
        use MergePathEnd::{Offers, WaitsOnChecksRead, WaitsOnSteps};
        let end = |change: fn(&mut PullRequest), status: Option<CiRunStatus>| {
            let mut shown = PullRequest {
                is_ready_to_merge: true,
                ..pull_request(7, PullRequestState::Open)
            };
            change(&mut shown);
            let checks = status.map(|it| [check("build", it, true)]);
            let checks = checks.as_ref().map(<[PullRequestCheck; 1]>::as_slice);
            MergePath::new(&shown, checks, None, &[], false, None).end
        };
        let needs_review: fn(&mut PullRequest) = |it| it.review = PullRequestReview::Required;
        let people_or_conflicts: [fn(&mut PullRequest); 4] = [
            needs_review,
            |it| it.review = PullRequestReview::ChangesRequested,
            |it| it.blocker = Some(PullRequestBlocker::Conflicts),
            |it| it.state = PullRequestState::Draft,
        ];

        assert_eq!(end(|_| {}, Some(Passed)), Offers(MergeAction::Merge));
        for holds_back in people_or_conflicts {
            assert_eq!(end(holds_back, Some(Passed)), WaitsOnSteps(1));
            assert_eq!(end(holds_back, Some(Running)), WaitsOnSteps(2));
        }
        assert_eq!(end(|_| {}, Some(Failed)), WaitsOnSteps(1));
        assert_eq!(
            end(|_| {}, Some(Running)),
            Offers(MergeAction::MergeWhenReady)
        );
        assert_eq!(end(|_| {}, None), WaitsOnChecksRead);
    }

    #[test]
    fn a_settled_one_ends_on_what_became_of_it_with_no_conflict_base_or_rule_to_clear() {
        for blocker in [
            PullRequestBlocker::Conflicts,
            PullRequestBlocker::BehindBase,
            PullRequestBlocker::Blocked,
        ] {
            let ended = |state| {
                let shown = PullRequest {
                    blocker: Some(blocker),
                    auto_merges_when_ready: true,
                    ..pull_request(7, state)
                };
                let path = MergePath::new(&shown, Some(&[]), None, &[], true, None);
                (path.steps, path.end)
            };
            let merged = MergePathEnd::Merged { is_outgrown: true };

            assert_eq!(
                ended(PullRequestState::Closed),
                (vec![], MergePathEnd::Closed)
            );
            assert_eq!(ended(PullRequestState::Merged), (vec![], merged));
        }
    }

    #[test]
    fn a_settled_one_keeps_its_checks_and_approval_and_no_step_that_waits() {
        let merged = |review| {
            let shown = PullRequest {
                review,
                blocker: Some(PullRequestBlocker::Blocked),
                has_conflict_answer: false,
                ..pull_request(7, PullRequestState::Merged)
            };
            steps_of(&MergePath::new(
                &shown,
                Some(&[check("build", Passed, true)]),
                None,
                &[],
                false,
                None,
            ))
        };

        assert_eq!(
            merged(PullRequestReview::Approved),
            [(Checks, Passed), (Review, Passed)]
        );
        assert_eq!(merged(PullRequestReview::Required), [(Checks, Passed)]);
    }

    #[test]
    fn a_required_check_stopped_once_started_fails_and_one_skipped_does_not() {
        let mut skipped = check("build", Cancelled, true);
        assert_eq!(checks_status(std::slice::from_ref(&skipped)), Failed);
        skipped.is_skipped = true;
        assert_eq!(checks_status(&[skipped]), Passed);
    }

    #[test]
    fn the_threads_are_listed_under_the_review_where_there_is_one() {
        let threads = [review_thread("a.rs")];
        let listing = |review| {
            let shown = PullRequest {
                review,
                ..pull_request(7, PullRequestState::Open)
            };
            let path = MergePath::new(&shown, None, None, &threads, false, None);
            let listing = path.steps.iter().filter(|it| path.lists_threads(**it));
            listing.map(|it| it.kind).collect::<Vec<_>>()
        };

        assert_eq!(listing(PullRequestReview::Required), [Review]);
        assert_eq!(listing(PullRequestReview::NotRequired), [Comments]);
        let shown = pull_request(7, PullRequestState::Open);
        let path = MergePath::new(&shown, None, None, &[], false, None);
        assert_eq!(
            steps_of(&path),
            [(Conflicts, Passed), (ChecksNotRead, Running)]
        );
    }
}
