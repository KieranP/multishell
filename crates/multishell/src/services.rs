//! What each project's pull request host and CI service last said, as the
//! daemon of its host reads them. See Docs/design/services/reads.md.

use std::collections::HashMap;
use std::path::Path;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{
    BranchServices, CiRun, CiRunStatus, ProjectServices, PullRequest, PullRequestBlocker,
    PullRequestReview, PullRequestState, ServiceStanding,
};
use serde_json::{Value, json};

use crate::words::t;

#[derive(Default)]
struct Services(HashMap<ProjectId, ProjectServices>);

impl Global for Services {}

pub(crate) fn hear(project: ProjectId, services: ProjectServices, cx: &mut App) {
    cx.default_global::<Services>().0.insert(project, services);
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    cx.default_global::<Services>()
        .0
        .retain(|project, _| is_listed(project));
}

/// `None` until its project's first scan, and for a detached one.
pub(crate) fn of_worktree<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a BranchServices> {
    cx.try_global::<Services>()?
        .0
        .get(&worktree.project_id)?
        .branches
        .get(worktree.branch.as_ref()?)
}

/// Why nothing is read of the project, for its Integrations page; `None`
/// where nothing says so.
pub(crate) fn repository_fit_caption(
    project: &Path,
    integration: ServiceIntegration,
    cx: &App,
) -> Option<String> {
    let services = cx.try_global::<Services>()?.0.get(project)?;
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

fn service_name(integration: ServiceIntegration) -> &'static str {
    match integration {
        ServiceIntegration::CircleCi => "CircleCI",
        ServiceIntegration::GitHub => "GitHub",
    }
}

/// The pull request `worktrees show` prints.
pub(crate) fn pull_request_record(pull_request: &PullRequest) -> Value {
    let mut record = json!({
        "autoMergesWhenReady": pull_request.auto_merges_when_ready,
        "integration": ServiceIntegration::GitHub,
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
mod tests {
    use std::path::PathBuf;

    use multishell_daemon::{RemoteRepository, ServiceReading};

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
        let repository = RemoteRepository {
            owner: "octocat".to_owned(),
            name: "app".to_owned(),
        };
        let pull_request = PullRequest {
            number: 7,
            title: "Read runs".to_owned(),
            url: "https://github.com/octocat/app/pull/7".to_owned(),
            state: PullRequestState::Draft,
            review: PullRequestReview::ChangesRequested,
            blocker: Some(PullRequestBlocker::BehindBase),
            has_conflict_answer: true,
            auto_merges_when_ready: false,
            is_ready_to_merge: false,
            head_branch: "feat".to_owned(),
            head_commit: "abc".to_owned(),
            head_repository: repository,
            base_branch: "main".to_owned(),
            updated_at: 0,
        };
        let run = CiRun {
            id: "r1".to_owned(),
            branch: "feat".to_owned(),
            commit: "abc1234".to_owned(),
            subject: None,
            status: CiRunStatus::OnHold,
            is_finished: false,
            created_at: None,
            repository: None,
        };

        assert_eq!(
            pull_request_record(&pull_request),
            json!({
                "autoMergesWhenReady": false,
                "blocker": "behind-base",
                "integration": "github",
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
