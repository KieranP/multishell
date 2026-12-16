//! What each project's pull request host and CI service last said, as the
//! daemon of its host reads them. See Docs/design/services/reads.md.

mod ci_page;
mod glyphs;
mod landed_pull_request;
mod marks;
mod merge_path;
pub(crate) mod merging;
mod new_pull_request;
mod page_readings;
mod pages;
mod pending_merge;
mod pull_request_page;
mod wording;

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
#[cfg(test)]
use multishell_daemon::ServiceReading;
use multishell_daemon::{
    BranchServices, CiRun, CiRunStatus, ProjectServices, PullRequest, PullRequestBlocker,
    PullRequestReview, PullRequestState, ServiceStanding,
};
use serde_json::{Value, json};

use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(crate) use ci_page::{CiPage, ci_page, offers_ci_page, run_details_problem, run_list_problem};
pub(crate) use glyphs::{ci_run_glyph, merge_step_glyph, pull_request_glyph};
pub(crate) use landed_pull_request::landed_pull_request;
pub(crate) use marks::{PullRequestMark, ServiceMarks, ci_run_color};
pub(crate) use merge_path::{
    MergeAction, MergePath, MergePathEnd, MergeStep, MergeStepKind, check_name, merge_path,
    spoken_check,
};
pub(crate) use merging::{is_cancelling_auto_merge, pending_merge, perform_merge_action};
pub(crate) use new_pull_request::create_pull_request;
pub(crate) use page_readings::{
    failure_report_of, forget_pages_but, hear_ci_page, hear_page, workflows_of,
};
#[cfg(test)]
pub(crate) use pages::asked_pages_for_test;
pub(crate) use pages::{
    PullRequestOffer, is_web_address, open_ci_job, open_ci_run, open_page, open_pull_request,
    pull_request_offer,
};
pub(crate) use pending_merge::{MergeFormContent, PendingMerge, method_name};
pub(crate) use pull_request_page::{
    PullRequestPage, offers_pull_request_page, pull_request_notes, pull_request_page,
};
pub(crate) use wording::{
    ServiceWords, ci_status_text, run_start_text, spoken_ci_status, state_text,
};

#[derive(Default)]
pub(crate) struct Services(HashMap<ProjectId, HeardServices>);

struct HeardServices {
    services: ProjectServices,
    /// A failed read tells its last answer's age as of then.
    heard_at: SystemTime,
}

impl Global for Services {}

pub(crate) fn hear(project: ProjectId, services: ProjectServices, cx: &mut App) {
    let heard = HeardServices {
        services,
        heard_at: SystemTime::now(),
    };
    cx.default_global::<Services>().0.insert(project, heard);
    merging::weigh_merges(cx);
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    cx.default_global::<Services>()
        .0
        .retain(|project, _| is_listed(project));
}

fn heard_of_project<'a>(project: &Path, cx: &'a App) -> Option<&'a ProjectServices> {
    Some(&cx.try_global::<Services>()?.0.get(project)?.services)
}

/// `None` until its project's first scan, and for a detached one.
pub(crate) fn of_worktree<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a BranchServices> {
    heard_of_project(&worktree.project_id, cx)?
        .branches
        .get(worktree.branch.as_ref()?)
}

pub(crate) fn marks_of(worktree: &Worktree, cx: &App) -> ServiceMarks {
    of_worktree(worktree, cx)
        .map(ServiceMarks::of)
        .unwrap_or_default()
}

pub(crate) fn words_of(worktree: &Worktree, cx: &App) -> Option<ServiceWords> {
    let heard_at = heard_at(&worktree.project_id, cx)?;
    ServiceWords::of(of_worktree(worktree, cx)?, heard_at, SystemTime::now())
}

fn heard_at(project: &Path, cx: &App) -> Option<SystemTime> {
    Some(cx.try_global::<Services>()?.0.get(project)?.heard_at)
}

/// Why nothing is read of the project, for its Integrations page; `None`
/// where nothing says so.
pub(crate) fn repository_fit_caption(
    project: &Path,
    integration: ServiceIntegration,
    cx: &App,
) -> Option<String> {
    let services = heard_of_project(project, cx)?;
    let reading = [services.pull_requests, services.ci_runs]
        .into_iter()
        .flatten()
        .find(|it| it.integration == integration)?;
    let service = service_name(integration);
    match reading.standing {
        ServiceStanding::Read => None,
        ServiceStanding::NotHosted => Some(t!("integrations-not-hosted", service = service)),
        ServiceStanding::NotConfigured => {
            Some(t!("integrations-not-configured", service = service))
        }
    }
}

fn is_turned_on(integration: ServiceIntegration, project: &Path, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.project(project))
        .is_some_and(|project| project.settings.enables(integration))
}

pub(crate) fn service_name(integration: ServiceIntegration) -> &'static str {
    match integration {
        ServiceIntegration::CircleCi => "CircleCI",
        ServiceIntegration::GitHub => "GitHub",
    }
}

/// The pull request `worktrees show` prints.
pub(crate) fn pull_request_record(pull_request: &PullRequest, is_outgrown: bool) -> Value {
    let mut record = json!({
        "autoMergesWhenReady": pull_request.auto_merges_when_ready,
        "integration": ServiceIntegration::GitHub,
        "isOutgrown": is_outgrown,
        "number": pull_request.number,
        "review": match pull_request.review {
            PullRequestReview::Approved => "approved",
            PullRequestReview::ChangesRequested => "changes-requested",
            PullRequestReview::Required => "required",
            PullRequestReview::NotRequired => "not-required",
        },
        "state": match pull_request.state {
            PullRequestState::Open => "open",
            PullRequestState::Draft => "draft",
            PullRequestState::Closed => "closed",
            PullRequestState::Merged => "merged",
        },
        "title": pull_request.title,
        "url": pull_request.url,
    });
    if let Some(blocker) = pull_request.blocker {
        record["blocker"] = json!(match blocker {
            PullRequestBlocker::Conflicts => "conflicts",
            PullRequestBlocker::BehindBase => "behind-base",
            PullRequestBlocker::Blocked => "blocked",
        });
    }
    record
}

/// The branch's newest run, as `worktrees show` prints it.
pub(crate) fn ci_run_record(run: &CiRun) -> Value {
    json!({
        "branch": run.branch,
        "commit": run.commit,
        "integration": ServiceIntegration::CircleCi,
        "status": match run.status {
            CiRunStatus::Passed => "passed",
            CiRunStatus::Failed => "failed",
            CiRunStatus::Running => "running",
            CiRunStatus::OnHold => "on-hold",
            CiRunStatus::Cancelled => "cancelled",
            CiRunStatus::Unknown => "unknown",
        },
    })
}

#[cfg(test)]
pub(crate) fn hear_branch_for_test(worktree: &Worktree, branch: BranchServices, cx: &mut App) {
    let reading = |integration| ServiceReading {
        integration,
        has_answered: true,
        standing: ServiceStanding::Read,
    };
    let services = ProjectServices {
        is_pull_request_host_installed: true,
        can_read_ci_runs: true,
        pull_requests: Some(reading(ServiceIntegration::GitHub)),
        ci_runs: Some(reading(ServiceIntegration::CircleCi)),
        branches: worktree
            .branch
            .clone()
            .map(|it| (it, branch))
            .into_iter()
            .collect(),
        ..ProjectServices::default()
    };
    hear(worktree.project_id.clone(), services, cx);
}

#[cfg(test)]
pub(crate) mod samples {
    use multishell_daemon::{
        CiJob, CiRunDetails, CiWorkflow, PullRequestCheck, RemoteRepository, ReviewThread,
    };

    use super::*;

    pub(crate) fn check(name: &str, status: CiRunStatus, is_required: bool) -> PullRequestCheck {
        PullRequestCheck {
            name: name.to_owned(),
            workflow: None,
            status,
            is_required,
            link: Some(format!("https://github.com/octocat/app/runs/{name}")),
            is_skipped: false,
        }
    }

    pub(crate) fn review_thread(path: &str) -> ReviewThread {
        ReviewThread {
            path: path.to_owned(),
            line: Some(12),
            original_line: Some(10),
            is_outdated: false,
            author: Some("octocat".to_owned()),
            text: "Guard it.".to_owned(),
            url: Some("https://github.com/octocat/app/pull/7#discussion_r1".to_owned()),
        }
    }

    pub(crate) fn pull_request(number: u64, state: PullRequestState) -> PullRequest {
        PullRequest {
            number,
            title: "Read runs".to_owned(),
            url: format!("https://github.com/octocat/app/pull/{number}"),
            state,
            review: PullRequestReview::NotRequired,
            blocker: None,
            has_conflict_answer: true,
            auto_merges_when_ready: false,
            is_ready_to_merge: false,
            head_branch: "feat".to_owned(),
            head_commit: "abc1234".to_owned(),
            head_repository: RemoteRepository {
                owner: "octocat".to_owned(),
                name: "app".to_owned(),
            },
            base_branch: "main".to_owned(),
            updated_at: 0,
        }
    }

    pub(crate) fn ci_job(name: &str, status: CiRunStatus) -> CiJob {
        CiJob {
            id: Some(format!("{name}-id")),
            name: name.to_owned(),
            status,
        }
    }

    /// Of `ci_run`'s run, with one workflow named `ci`.
    pub(crate) fn ci_run_details(jobs: Vec<CiJob>) -> CiRunDetails {
        CiRunDetails {
            run: "r1".to_owned(),
            workflows: Some(vec![CiWorkflow {
                name: "ci".to_owned(),
                status: CiRunStatus::Failed,
                jobs,
            }]),
            failure: None,
            report: None,
            report_failure: None,
        }
    }

    pub(crate) fn ci_run(commit: &str, status: CiRunStatus) -> CiRun {
        CiRun {
            id: "r1".to_owned(),
            branch: "feat".to_owned(),
            commit: commit.to_owned(),
            subject: None,
            status,
            is_finished: false,
            created_at: None,
            repository: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn reading(integration: ServiceIntegration, standing: ServiceStanding) -> ServiceReading {
        ServiceReading {
            integration,
            has_answered: false,
            standing,
        }
    }

    #[test]
    fn the_integrations_page_says_why_a_repository_is_not_read_and_nothing_where_it_is() {
        let project = PathBuf::from("/code/widgets");
        let caption = |pull_requests, ci_runs, integration| {
            let cx = gpui::TestAppContext::single();
            cx.update(|cx| {
                let services = ProjectServices {
                    pull_requests: Some(reading(ServiceIntegration::GitHub, pull_requests)),
                    ci_runs: Some(reading(ServiceIntegration::CircleCi, ci_runs)),
                    ..ProjectServices::default()
                };
                hear(project.clone(), services, cx);
                repository_fit_caption(&project, integration, cx)
            })
        };
        use ServiceStanding::{NotConfigured, NotHosted, Read};

        assert_eq!(
            caption(NotHosted, Read, ServiceIntegration::GitHub).as_deref(),
            Some("This repository is not on GitHub, so nothing is read.")
        );
        assert_eq!(caption(NotHosted, Read, ServiceIntegration::CircleCi), None);
        assert_eq!(
            caption(Read, NotConfigured, ServiceIntegration::CircleCi).as_deref(),
            Some("This repository has no CircleCI configuration, so no runs are read.")
        );
    }

    #[test]
    fn a_worktree_has_the_services_of_the_branch_it_has_out_until_its_project_goes() {
        let project = PathBuf::from("/code/widgets");
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            project.clone(),
            "abc".to_owned(),
        );
        worktree.branch = Some("feat".to_owned());
        let services = ProjectServices {
            branches: [("feat".to_owned(), BranchServices::default())].into(),
            ..ProjectServices::default()
        };
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            hear(project, services, cx);
            assert!(of_worktree(&worktree, cx).is_some());
            worktree.branch = Some("other".to_owned());
            assert!(of_worktree(&worktree, cx).is_none());

            worktree.branch = Some("feat".to_owned());
            forget_projects_but(|_| false, cx);
            assert!(of_worktree(&worktree, cx).is_none());
        });
    }

    #[test]
    fn a_pull_request_and_a_run_are_described_in_the_helpers_words() {
        let pull_request = PullRequest {
            review: PullRequestReview::ChangesRequested,
            blocker: Some(PullRequestBlocker::BehindBase),
            ..samples::pull_request(7, PullRequestState::Draft)
        };
        let run = samples::ci_run("abc1234", CiRunStatus::OnHold);

        assert_eq!(
            pull_request_record(&pull_request, true),
            json!({
                "autoMergesWhenReady": false,
                "blocker": "behind-base",
                "integration": "github",
                "isOutgrown": true,
                "number": 7,
                "review": "changes-requested",
                "state": "draft",
                "title": "Read runs",
                "url": "https://github.com/octocat/app/pull/7",
            })
        );
        assert_eq!(
            ci_run_record(&run),
            json!({
                "branch": "feat",
                "commit": "abc1234",
                "integration": "circleci",
                "status": "on-hold",
            })
        );
    }
}
