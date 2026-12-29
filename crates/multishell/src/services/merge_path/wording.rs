//! What the pull request page says of each step, of where they end and of checks
//! that may be out of date.

use multishell_core::model::settings::ServiceIntegration;
use multishell_services::{CiRunStatus, PullRequestCheck};

use super::{MergeAction, MergePath, MergePathEnd, MergeStep, MergeStepKind};
use crate::services::pending_merge::SentMerge;
use crate::services::service_name;
use crate::services::wording::{pull_request_state_text, spoken_ci_status};
use crate::spoken::parts_in_turn;
use crate::words::t;

impl MergeAction {
    pub(crate) fn title(self) -> String {
        match self {
            MergeAction::Merge => t!("action-merge"),
            MergeAction::MergeWhenReady => t!("action-merge-when-ready"),
            MergeAction::CancelAutoMerge => t!("action-cancel-auto-merge"),
        }
    }
}

impl MergePath<'_> {
    fn base(&self) -> &str {
        &self.pull_request.base_branch
    }

    /// Said under the card; one with none read before it is the checks step's own.
    pub(crate) fn stale_checks_note(&self) -> Option<String> {
        let (checks, reason) = (self.checks?, self.checks_problem.as_deref()?);
        Some(match checks {
            [] => t!("merge-path-not-read-again", reason = reason),
            _ => t!("merge-path-stale-checks", reason = reason),
        })
    }

    pub(crate) fn step_title(&self, step: MergeStep) -> String {
        match step.kind {
            MergeStepKind::Draft => t!("merge-path-draft"),
            MergeStepKind::Conflicts => match step.status {
                CiRunStatus::Failed => t!("pull-request-conflicts", base = self.base()),
                CiRunStatus::Running | CiRunStatus::Unknown => {
                    t!("merge-path-checking-conflicts", base = self.base())
                }
                CiRunStatus::Passed | CiRunStatus::OnHold | CiRunStatus::Cancelled => {
                    t!("merge-path-no-conflicts", base = self.base())
                }
            },
            MergeStepKind::BehindBase => t!("pull-request-behind-base", base = self.base()),
            MergeStepKind::Checks => t!("merge-path-checks"),
            MergeStepKind::ChecksNotRead => match self.checks_problem {
                None => t!("merge-path-reading"),
                Some(_) => t!("merge-path-not-read"),
            },
            MergeStepKind::Comments => t!("merge-path-comments"),
            MergeStepKind::Review => match step.status {
                CiRunStatus::Failed => t!("pull-request-changes-requested"),
                CiRunStatus::Passed => t!("merge-path-review-approved"),
                CiRunStatus::Running
                | CiRunStatus::OnHold
                | CiRunStatus::Cancelled
                | CiRunStatus::Unknown => t!("merge-path-waiting-on-review"),
            },
            MergeStepKind::BlockedByRules => t!("merge-path-rule", base = self.base()),
        }
    }

    /// What fixes a step that needs the user, whom it waits on, or a count.
    pub(crate) fn step_hint(&self, step: MergeStep) -> Option<String> {
        let service = service_name(ServiceIntegration::GitHub);
        let merges_base = || t!("merge-path-merge-base", base = self.base());
        match step.kind {
            MergeStepKind::Draft => Some(t!("merge-path-draft-hint", service = service)),
            MergeStepKind::Conflicts => (step.status == CiRunStatus::Failed).then(merges_base),
            MergeStepKind::BehindBase => Some(merges_base()),
            MergeStepKind::Checks => self.checks.map(checks_summary),
            MergeStepKind::ChecksNotRead => {
                let reason = self.checks_problem.as_deref();
                reason.map(|it| t!("merge-path-read-again", reason = it))
            }
            MergeStepKind::Comments => {
                Some(t!("merge-path-unresolved", count = self.threads.len()))
            }
            MergeStepKind::Review => self.review_hint(step),
            MergeStepKind::BlockedByRules => Some(t!("merge-path-rule-hint", service = service)),
        }
    }

    fn review_hint(&self, step: MergeStep) -> Option<String> {
        let wait = (step.status == CiRunStatus::OnHold).then(|| t!("merge-path-review-hint"));
        let threads = self
            .lists_threads(step)
            .then(|| t!("merge-path-unresolved-comments", count = self.threads.len()));
        let parts: Vec<String> = wait.into_iter().chain(threads).collect();
        (!parts.is_empty()).then(|| parts.join(". "))
    }

    pub(crate) fn end_title(&self) -> String {
        match self.end {
            MergePathEnd::Closed | MergePathEnd::Merged { .. } => {
                pull_request_state_text(self.pull_request)
            }
            MergePathEnd::Offers(MergeAction::Merge)
            | MergePathEnd::Sent(_)
            | MergePathEnd::WaitsOnChecksRead
            | MergePathEnd::WaitsOnSteps(_) => t!("merge-path-merge-into", base = self.base()),
            MergePathEnd::Offers(MergeAction::MergeWhenReady) => {
                t!("merge-path-merge-when-ready")
            }
            MergePathEnd::Offers(MergeAction::CancelAutoMerge) => {
                t!("merge-path-auto-merges", base = self.base())
            }
        }
    }

    pub(crate) fn end_hint(&self) -> Option<String> {
        match self.end {
            MergePathEnd::Closed => Some(t!(
                "merge-path-closed-hint",
                service = service_name(ServiceIntegration::GitHub)
            )),
            MergePathEnd::Merged { is_outgrown } => {
                is_outgrown.then(|| t!("merge-path-outgrown-hint"))
            }
            MergePathEnd::Offers(MergeAction::Merge) => None,
            MergePathEnd::Sent(answer) => {
                let service = service_name(ServiceIntegration::GitHub);
                Some(match answer {
                    SentMerge::Accepted => t!("merge-path-taken-hint", service = service),
                    SentMerge::Unanswered => t!("merge-path-unanswered-hint", service = service),
                })
            }
            MergePathEnd::Offers(MergeAction::MergeWhenReady) => {
                Some(t!("merge-path-merge-when-ready-hint"))
            }
            MergePathEnd::Offers(MergeAction::CancelAutoMerge) => {
                Some(t!("merge-path-auto-merges-hint"))
            }
            MergePathEnd::WaitsOnChecksRead => Some(match self.checks_problem {
                None => t!("merge-path-waits-on-reading"),
                Some(_) => t!("merge-path-waits-on-read"),
            }),
            MergePathEnd::WaitsOnSteps(count) => Some(t!("merge-path-steps-left", count = count)),
        }
    }
}

/// `2 of 4 required passed, 1 failing, 1 not run. 1 optional failed`: one
/// skipped, which a merge gets past, is counted apart from the failing.
fn checks_summary(checks: &[PullRequestCheck]) -> String {
    let required: Vec<&PullRequestCheck> = checks.iter().filter(|it| it.is_required).collect();
    let count =
        |holds: &dyn Fn(&PullRequestCheck) -> bool| required.iter().filter(|it| holds(it)).count();
    let passed = count(&|it| it.status == CiRunStatus::Passed);
    let failing = count(&PullRequestCheck::fails_as_required);
    let running = count(&PullRequestCheck::is_under_way);
    let not_run = required.len() - passed - failing - running;
    let mut parts = vec![match required.len() {
        0 => t!("merge-path-none-required"),
        total => t!(
            "merge-path-required-passed",
            passed = passed.to_string(),
            count = total
        ),
    }];
    if failing > 0 {
        parts.push(t!("merge-path-failing", count = failing));
    }
    if running > 0 {
        parts.push(t!("merge-path-running", count = running));
    }
    if not_run > 0 {
        parts.push(t!("merge-path-not-run", count = not_run));
    }
    let summary = parts.join(", ");
    let optional_failed = checks
        .iter()
        .filter(|it| !it.is_required && it.status == CiRunStatus::Failed)
        .count();
    match optional_failed {
        0 => summary,
        count => {
            let optional = t!("merge-path-optional-failed", count = count);
            format!("{summary}. {optional}")
        }
    }
}

/// `CI / build`, or the name alone where the host groups it in no workflow.
pub(crate) fn check_name(check: &PullRequestCheck) -> String {
    match &check.workflow {
        Some(workflow) => format!("{workflow} / {}", check.name),
        None => check.name.clone(),
    }
}

pub(crate) fn spoken_check(check: &PullRequestCheck) -> String {
    let status = spoken_ci_status(check.status);
    let required = check.is_required.then(|| t!("panel-required"));
    let parts = [Some(check_name(check)), required, Some(status)];
    parts_in_turn(parts)
}

#[cfg(test)]
mod tests {
    use CiRunStatus::{Cancelled, Failed, Passed, Running};
    use multishell_services::{
        PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState,
    };

    use super::*;
    use crate::services::samples::{check, pull_request, review_thread};

    fn hints(path: &MergePath<'_>) -> Vec<(String, Option<String>)> {
        let steps = path.steps.iter();
        steps
            .map(|it| (path.step_title(*it), path.step_hint(*it)))
            .collect()
    }

    #[test]
    fn the_checks_are_counted_by_what_the_required_ones_did() {
        let skipped = PullRequestCheck {
            is_skipped: true,
            ..check("docs", Cancelled, true)
        };
        let required = [
            check("a", Passed, true),
            check("b", Failed, true),
            check("c", Cancelled, true),
            check("d", Running, true),
            skipped,
        ];
        assert_eq!(
            checks_summary(&required),
            "1 of 5 required passed, 2 failing, 1 running, 1 not run"
        );
        assert_eq!(
            checks_summary(&[check("a", Passed, true), check("lint", Failed, false)]),
            "1 of 1 required passed. 1 optional failed"
        );
        assert_eq!(
            checks_summary(&[check("a", Passed, false)]),
            "None required"
        );
    }

    #[test]
    fn a_review_waited_on_says_so_then_counts_its_comments() {
        let shown = PullRequest {
            review: PullRequestReview::Required,
            ..pull_request(7, PullRequestState::Draft)
        };
        let threads = [review_thread("a.rs"), review_thread("b.rs")];
        let path = MergePath::new(&shown, Some(&[]), None, &threads, false, None);

        let said = |title: &str, hint: Option<&str>| (title.to_owned(), hint.map(str::to_owned));
        assert_eq!(
            hints(&path),
            [
                said("Still a draft", Some("Mark it ready for review on GitHub")),
                said("No conflicts with main", None),
                said(
                    "Waiting on a review",
                    Some("A person, so this may take a while. 2 unresolved comments")
                ),
            ]
        );
        assert_eq!(path.end_title(), "Merge into main");
        assert_eq!(path.end_hint().unwrap(), "2 steps above to clear first");
    }

    #[test]
    fn a_step_to_clear_is_titled_by_what_is_wrong_and_says_what_fixes_it() {
        let last_step = |change: fn(&mut PullRequest)| {
            let mut shown = pull_request(7, PullRequestState::Open);
            change(&mut shown);
            let path = MergePath::new(&shown, Some(&[]), None, &[], false, None);
            let (title, hint) = hints(&path).pop().unwrap();
            format!("{title}: {}", hint.unwrap_or_default())
        };

        assert_eq!(
            last_step(|it| it.blocker = Some(PullRequestBlocker::Conflicts)),
            "Conflicts with main: Merge main into this branch and push"
        );
        assert_eq!(
            last_step(|it| it.blocker = Some(PullRequestBlocker::BehindBase)),
            "Behind main: Merge main into this branch and push"
        );
        assert_eq!(
            last_step(|it| it.blocker = Some(PullRequestBlocker::Blocked)),
            "A rule on main: GitHub names it on the pull request"
        );
        assert_eq!(
            last_step(|it| it.has_conflict_answer = false),
            "Checking for conflicts with main: "
        );
        assert_eq!(
            last_step(|it| it.review = PullRequestReview::ChangesRequested),
            "Changes requested: "
        );
        assert_eq!(
            last_step(|it| it.review = PullRequestReview::Approved),
            "Review approved: "
        );
    }

    #[test]
    fn the_end_says_what_it_offers_what_it_waits_on_or_what_became_of_it() {
        let end = |change: fn(&mut PullRequest), checks: Option<CiRunStatus>, sent| {
            let mut shown = pull_request(7, PullRequestState::Open);
            change(&mut shown);
            let checks = checks.map(|it| [check("build", it, true)]);
            let checks = checks.as_ref().map(<[PullRequestCheck; 1]>::as_slice);
            let path = MergePath::new(&shown, checks, None, &[], true, sent);
            format!(
                "{}: {}",
                path.end_title(),
                path.end_hint().unwrap_or_default()
            )
        };

        assert_eq!(end(|_| {}, Some(Passed), None), "Merge into main: ");
        assert_eq!(
            end(|_| {}, Some(Running), None),
            "Merge when ready: Merges once the steps above clear, after you confirm"
        );
        assert_eq!(
            end(|it| it.auto_merges_when_ready = true, Some(Running), None),
            "Merges into main by itself: Once the steps above clear"
        );
        assert_eq!(
            end(|_| {}, Some(Passed), Some(SentMerge::Accepted)),
            "Merge into main: GitHub took the merge; the list shows it at the next read"
        );
        assert_eq!(
            end(|_| {}, Some(Passed), Some(SentMerge::Unanswered)),
            "Merge into main: GitHub did not say whether it took the merge; \
             the list shows it at the next read"
        );
        assert_eq!(
            end(|_| {}, None, None),
            "Merge into main: Once the checks are read"
        );
        assert_eq!(
            end(|it| it.state = PullRequestState::Closed, None, None),
            "Closed without merging: Open a new one, or reopen it on GitHub where it allows"
        );
        assert_eq!(
            end(|it| it.state = PullRequestState::Merged, None, None),
            "Merged into main: Open a new pull request for the commits since"
        );
    }

    #[test]
    fn a_failed_read_is_the_steps_own_until_one_answers_and_a_note_after() {
        let shown = pull_request(7, PullRequestState::Open);
        let read = |checks: Option<&'static [PullRequestCheck]>| {
            let problem = Some("It did not answer in time.".to_owned());
            let path = MergePath::new(&shown, checks, problem, &[], false, None);
            (
                hints(&path).last().unwrap().clone(),
                path.stale_checks_note(),
            )
        };

        let reason = "It did not answer in time.";
        let unread = MergePath::new(&shown, None, None, &[], false, None);
        let reading = ("Reading the checks".to_owned(), None);
        assert_eq!(hints(&unread).pop().unwrap(), reading);

        let ((title, hint), note) = read(None);
        assert_eq!(title, "Checks not read");
        assert_eq!(
            hint.unwrap(),
            format!("Multishell reads again at the next poll. Last read: {reason}")
        );
        assert_eq!(note, None);
        assert_eq!(
            read(Some(&[])).1.unwrap(),
            format!("Checks not read again: {reason}")
        );
    }

    #[test]
    fn a_check_is_spoken_with_its_workflow_whether_it_is_required_and_how_it_went() {
        let grouped = PullRequestCheck {
            workflow: Some("CI".to_owned()),
            ..check("build", Passed, true)
        };
        assert_eq!(spoken_check(&grouped), "CI / build, Required, passed");
        assert_eq!(spoken_check(&check("lint", Failed, false)), "lint, failed");
    }
}
