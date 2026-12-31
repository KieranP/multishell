//! What a row's tooltip, the panel's pages and a screen reader say of a pull
//! request and a CI run, and why either may be old.

use std::time::{Duration, SystemTime};

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::short_commit;
use multishell_services::{
    BranchServices, CiRun, CiRunStatus, PullRequest, PullRequestBlocker, PullRequestReview,
    PullRequestState, ServiceReadFailure, ServiceReadProblem,
};

use super::service_name;
use crate::local_time::{age_text, clock_text};
use crate::spoken::parts_in_turn;
use crate::words::t;

/// The words of a row that draws a glyph for either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServiceWords {
    /// The pull request's number and title, its state, the run, and why any
    /// of it may be old, a line each.
    pub(crate) tooltip: String,
    pub(crate) pull_request: Option<String>,
    pub(crate) ci_run: Option<String>,
    /// All of it in the row's own label, as a reader has no tooltip to hover.
    pub(crate) spoken: String,
}

impl ServiceWords {
    /// `None` where no glyph is drawn, so a failed read alone says nothing.
    pub(super) fn of(services: &BranchServices, now: SystemTime) -> Option<ServiceWords> {
        if services.pull_request.is_none() && services.ci_run.is_none() {
            return None;
        }
        let problem = services
            .read_problem
            .as_ref()
            .map(|it| read_problem_text(it, now));
        let ci_run = services
            .ci_run
            .as_ref()
            .map(|run| ci_run_text(run, services.local_tip.as_deref()));
        let mut lines = Vec::new();
        let mut pull_request = None;
        if let Some(it) = &services.pull_request {
            pull_request = Some(if services.is_pull_request_outgrown {
                let outgrown = outgrown_text(it);
                lines.push(outgrown.clone());
                outgrown
            } else {
                let state = pull_request_state_text(it);
                lines.push(t!(
                    "pull-request-number-title",
                    number = it.number.to_string(),
                    title = it.title.as_str()
                ));
                lines.push(state.clone());
                t!(
                    "spoken-pull-request",
                    number = it.number.to_string(),
                    state = state
                )
            });
        }
        lines.extend(ci_run.clone());
        lines.extend(problem.clone());
        let spoken = parts_in_turn([pull_request.clone(), ci_run.clone(), problem]);
        Some(ServiceWords {
            tooltip: lines.join("\n"),
            pull_request,
            ci_run,
            spoken,
        })
    }
}

/// Its state, then what its reviews add up to, what holds it back and whether
/// it merges by itself: `Approved · Conflicts with main`.
pub(crate) fn pull_request_state_text(pull_request: &PullRequest) -> String {
    let base = || pull_request.base_branch.as_str();
    let review = pull_request.review;
    let mut parts = vec![match pull_request.state {
        PullRequestState::Closed => return t!("pull-request-closed"),
        PullRequestState::Merged => return t!("pull-request-merged", base = base()),
        PullRequestState::Draft => t!("pull-request-draft"),
        PullRequestState::Open => match review {
            PullRequestReview::Approved => t!("pull-request-approved"),
            PullRequestReview::ChangesRequested => t!("pull-request-changes-requested"),
            PullRequestReview::NotRequired => t!("pull-request-open"),
            PullRequestReview::Required => t!("pull-request-review-required"),
        },
    }];
    parts.extend(pull_request.blocker.and_then(|blocker| match blocker {
        PullRequestBlocker::BehindBase => Some(t!("pull-request-behind-base", base = base())),
        PullRequestBlocker::Conflicts => Some(t!("pull-request-conflicts", base = base())),
        // A review still wanted is reason enough for GitHub's BLOCKED, and its words say it.
        PullRequestBlocker::Blocked => match review {
            PullRequestReview::Required | PullRequestReview::ChangesRequested => None,
            PullRequestReview::Approved | PullRequestReview::NotRequired => {
                Some(t!("pull-request-blocked", base = base()))
            }
        },
    }));
    if pull_request.is_ready_to_merge && review != PullRequestReview::ChangesRequested {
        parts.push(t!("pull-request-ready"));
    }
    if pull_request.auto_merges_when_ready {
        parts.push(t!("pull-request-auto-merge"));
    }
    parts.join(" · ")
}

/// A merged pull request its branch has gone past.
pub(super) fn outgrown_text(pull_request: &PullRequest) -> String {
    t!(
        "pull-request-outgrown",
        number = pull_request.number.to_string()
    )
}

/// `CircleCI passed`, and the commit it ran where that is not `local_tip`.
fn ci_run_text(run: &CiRun, local_tip: Option<&str>) -> String {
    let status = ci_status_text(run.status);
    match local_tip {
        Some(tip) if !run.ran(tip) => t!(
            "ci-other-commit",
            status = status,
            commit = short_commit(&run.commit)
        ),
        _ => status,
    }
}

pub(crate) fn ci_status_text(status: CiRunStatus) -> String {
    let service = service_name(ServiceIntegration::CircleCi);
    match status {
        CiRunStatus::Passed => t!("ci-passed", service = service),
        CiRunStatus::Failed => t!("ci-failed", service = service),
        CiRunStatus::Running => t!("ci-running", service = service),
        CiRunStatus::OnHold => t!("ci-on-hold", service = service),
        CiRunStatus::Cancelled => t!("ci-cancelled", service = service),
        CiRunStatus::Unknown => t!("ci-unknown", service = service),
    }
}

/// What a glyph draws and the name beside it does not say.
pub(crate) fn spoken_ci_status(status: CiRunStatus) -> String {
    match status {
        CiRunStatus::Passed => t!("spoken-ci-passed"),
        CiRunStatus::Failed => t!("spoken-ci-failed"),
        CiRunStatus::Running => t!("spoken-ci-running"),
        CiRunStatus::OnHold => t!("spoken-ci-on-hold"),
        CiRunStatus::Cancelled => t!("spoken-ci-cancelled"),
        CiRunStatus::Unknown => t!("spoken-ci-unknown"),
    }
}

/// An earlier run's line.
pub(crate) fn run_headline(run: &CiRun) -> String {
    let subject = run.subject.clone();
    subject.unwrap_or_else(|| short_commit(&run.commit))
}

/// `Started 4 minutes ago · the local tip`, saying nothing of a tip unknown.
pub(crate) fn run_start_text(run: &CiRun, local_tip: Option<&str>, now: SystemTime) -> String {
    let created_at = run
        .created_at
        .and_then(|it| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(it)));
    let started = created_at
        .and_then(|it| age_text(it, now))
        .map(|age| t!("ci-started", age = age));
    let tip = local_tip.map(|tip| match run.ran(tip) {
        true => t!("ci-the-local-tip"),
        false => t!("ci-not-the-local-tip"),
    });
    let parts: Vec<String> = [started, tip].into_iter().flatten().collect();
    parts.join(" · ")
}

pub(super) fn read_problem_text(problem: &ServiceReadProblem, now: SystemTime) -> String {
    let reason = failure_text(&problem.failure, problem.source.integration());
    match problem.answered_at {
        Some(answered_at) => t!(
            "services-stale",
            when = clock_text(answered_at, now),
            reason = reason
        ),
        None => t!("services-never-read", reason = reason),
    }
}

pub(super) fn failure_text(
    failure: &ServiceReadFailure,
    integration: ServiceIntegration,
) -> String {
    let service = service_name(integration);
    let tool = integration.executable_name();
    match failure {
        ServiceReadFailure::LoggedOut => t!("services-logged-out", service = service),
        ServiceReadFailure::NotHosted => t!("services-not-hosted", service = service),
        ServiceReadFailure::Said(said) => said.clone(),
        ServiceReadFailure::NotRun => t!("services-not-run", tool = tool),
        ServiceReadFailure::TimedOut => t!("services-timed-out"),
        ServiceReadFailure::Exited(status) => {
            t!("services-exited", tool = tool, status = status.to_string())
        }
        ServiceReadFailure::EndedBySignal(signal) => {
            t!(
                "services-ended-by-signal",
                tool = tool,
                signal = signal.to_string()
            )
        }
        ServiceReadFailure::UnreadableAnswer => t!("services-unreadable-answer"),
        ServiceReadFailure::PageNamesNoRepository(page) => {
            t!("services-page-names-no-repository", page = page.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_services::ServiceReadSource;

    use super::super::samples::{ci_run, pull_request};
    use super::*;

    fn words(services: &BranchServices) -> Option<ServiceWords> {
        ServiceWords::of(services, SystemTime::now())
    }

    fn logged_out(answered_at: Option<SystemTime>) -> Option<ServiceReadProblem> {
        Some(ServiceReadProblem {
            source: ServiceReadSource::PullRequests,
            failure: ServiceReadFailure::LoggedOut,
            answered_at,
        })
    }

    #[test]
    fn the_tooltip_is_the_number_and_title_then_the_state_then_the_run() {
        let said = words(&BranchServices {
            local_tip: Some("abc1234".to_owned()),
            pull_request: Some(PullRequest {
                review: PullRequestReview::Required,
                ..pull_request(44, PullRequestState::Open)
            }),
            ci_run: Some(ci_run("abc1234", CiRunStatus::Passed)),
            ..BranchServices::default()
        })
        .unwrap();

        assert_eq!(
            said.tooltip,
            "#44 Read runs\nReview required\nCircleCI passed"
        );
        assert_eq!(
            said.pull_request.as_deref(),
            Some("pull request 44, Review required")
        );
        assert_eq!(said.ci_run.as_deref(), Some("CircleCI passed"));
        assert_eq!(
            said.spoken,
            "pull request 44, Review required, CircleCI passed"
        );
    }

    #[test]
    fn a_run_is_read_out_in_the_words_for_what_its_glyph_draws() {
        let spoken = [
            CiRunStatus::Passed,
            CiRunStatus::Failed,
            CiRunStatus::Running,
            CiRunStatus::OnHold,
            CiRunStatus::Cancelled,
            CiRunStatus::Unknown,
        ]
        .map(spoken_ci_status);

        assert_eq!(
            spoken,
            [
                "passed",
                "failed",
                "running",
                "on hold",
                "cancelled",
                "status unknown"
            ]
        );
    }

    #[test]
    fn an_outgrown_pull_request_is_said_as_merged_before_the_branchs_last_commits() {
        let said = words(&BranchServices {
            pull_request: Some(pull_request(44, PullRequestState::Merged)),
            is_pull_request_outgrown: true,
            ci_run: Some(ci_run("abc1234", CiRunStatus::Passed)),
            ..BranchServices::default()
        })
        .unwrap();

        let outgrown = "#44 was merged before this branch's last commits";
        assert_eq!(said.tooltip, format!("{outgrown}\nCircleCI passed"));
        assert_eq!(said.pull_request.as_deref(), Some(outgrown));
        assert_eq!(said.spoken, format!("{outgrown}, CircleCI passed"));
    }

    #[test]
    fn a_run_of_another_commit_names_it_and_one_of_the_tips_short_form_does_not() {
        let tip = "9f2bcef611313c5e74b18f3fa2ea96498e378cde";
        let said = |commit, status| ci_run_text(&ci_run(commit, status), Some(tip));

        assert_eq!(
            said("1f8e7d6c5b", CiRunStatus::Running),
            "CircleCI running on 1f8e7d6, not the local tip"
        );
        assert_eq!(
            said("9f2bcef", CiRunStatus::Unknown),
            "CircleCI status unknown"
        );
        assert_eq!(
            ci_run_text(&ci_run("1f8e7d6c5b", CiRunStatus::OnHold), None),
            "CircleCI on hold, waiting on an approval"
        );
    }

    #[test]
    fn a_run_says_when_it_started_and_whether_it_ran_the_local_tip_where_either_is_known() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_240);
        let said = |created_at, local_tip| {
            let run = CiRun {
                created_at,
                ..ci_run("9f2bcef611", CiRunStatus::Passed)
            };
            run_start_text(&run, local_tip, now)
        };
        let started = Some(1_700_000_000);

        assert_eq!(
            said(started, Some("9f2bcef611")),
            "Started 4 minutes ago · the local tip"
        );
        assert_eq!(said(started, None), "Started 4 minutes ago");
        assert_eq!(said(None, Some("other0000")), "not the local tip");
        assert_eq!(said(None, None), "");
    }

    #[test]
    fn an_earlier_run_is_named_by_its_commits_subject_else_by_the_commit() {
        let run = ci_run("9f2bcef611", CiRunStatus::Passed);
        let described = CiRun {
            subject: Some("Guard the read".to_owned()),
            ..run.clone()
        };

        assert_eq!(run_headline(&described), "Guard the read");
        assert_eq!(run_headline(&run), "9f2bcef");
    }

    #[test]
    fn an_open_pull_request_says_its_review_what_holds_it_back_and_how_it_merges() {
        let open = pull_request(1, PullRequestState::Open);
        let said = |review, blocker, is_ready_to_merge, auto_merges_when_ready| {
            pull_request_state_text(&PullRequest {
                review,
                blocker,
                is_ready_to_merge,
                auto_merges_when_ready,
                ..open.clone()
            })
        };
        use PullRequestBlocker::{BehindBase, Blocked, Conflicts};
        use PullRequestReview::{Approved, ChangesRequested, NotRequired, Required};

        assert_eq!(
            said(Approved, Some(Conflicts), false, true),
            "Approved · Conflicts with main · Merges when ready"
        );
        assert_eq!(
            said(Approved, Some(Blocked), false, false),
            "Approved · Blocked from merging into main"
        );
        assert_eq!(
            said(Required, Some(Blocked), false, false),
            "Review required"
        );
        assert_eq!(
            said(ChangesRequested, None, true, false),
            "Changes requested"
        );
        assert_eq!(
            said(NotRequired, None, true, false),
            "Open · Ready to merge"
        );
        assert_eq!(
            said(NotRequired, Some(BehindBase), false, false),
            "Open · Behind main"
        );
    }

    #[test]
    fn a_settled_pull_request_says_only_how_it_ended() {
        let settled = |state| {
            pull_request_state_text(&PullRequest {
                blocker: Some(PullRequestBlocker::Conflicts),
                is_ready_to_merge: true,
                auto_merges_when_ready: true,
                ..pull_request(1, state)
            })
        };

        assert_eq!(settled(PullRequestState::Merged), "Merged into main");
        assert_eq!(settled(PullRequestState::Closed), "Closed without merging");
    }

    #[test]
    fn a_draft_says_what_holds_it_back_and_how_it_merges() {
        let draft = PullRequest {
            blocker: Some(PullRequestBlocker::Conflicts),
            is_ready_to_merge: true,
            auto_merges_when_ready: true,
            ..pull_request(1, PullRequestState::Draft)
        };

        assert_eq!(
            pull_request_state_text(&draft),
            "Draft · Conflicts with main · Ready to merge · Merges when ready"
        );
    }

    #[test]
    fn a_failed_read_says_why_and_since_when_in_the_tooltip_and_to_a_reader() {
        let now = SystemTime::now();
        let answered_at = now - Duration::from_secs(4 * 24 * 60 * 60);
        let services = BranchServices {
            pull_request: Some(pull_request(44, PullRequestState::Draft)),
            read_problem: logged_out(Some(answered_at)),
            ..BranchServices::default()
        };

        let said = ServiceWords::of(&services, now).unwrap();

        let problem = format!(
            "Not updated since {}: GitHub is not logged in",
            clock_text(answered_at, now)
        );
        assert_eq!(said.tooltip, format!("#44 Read runs\nDraft\n{problem}"));
        assert!(said.spoken.ends_with(&problem), "{}", said.spoken);
    }

    #[test]
    fn a_service_never_answered_is_not_read_yet_beside_the_one_that_was() {
        let services = BranchServices {
            ci_run: Some(ci_run("abc1234", CiRunStatus::Failed)),
            read_problem: logged_out(None),
            ..BranchServices::default()
        };

        assert_eq!(
            words(&services).unwrap().tooltip,
            "CircleCI failed\nNot read yet: GitHub is not logged in"
        );
    }

    #[test]
    fn a_row_drawing_neither_glyph_says_nothing_of_a_failed_read() {
        let services = BranchServices {
            read_problem: logged_out(None),
            ..BranchServices::default()
        };

        assert_eq!(words(&services), None);
    }

    #[test]
    fn every_failure_says_its_reason_by_the_service_or_the_tool() {
        use ServiceReadFailure::*;
        let said = |failure| failure_text(&failure, ServiceIntegration::CircleCi);

        assert_eq!(said(NotHosted), "This repository is not on CircleCI");
        assert_eq!(said(Said("boom".to_owned())), "boom");
        assert_eq!(said(NotRun), "circleci could not be run");
        assert_eq!(said(TimedOut), "It did not answer in time.");
        assert_eq!(said(Exited(4)), "circleci exited with status 4");
        assert_eq!(said(EndedBySignal(9)), "circleci was ended by signal 9");
        assert_eq!(said(UnreadableAnswer), "Its answer could not be read.");
        assert_eq!(
            said(PageNamesNoRepository("--admin".to_owned())),
            "The pull request's page, --admin, names no repository."
        );
    }
}
