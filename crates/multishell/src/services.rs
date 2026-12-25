//! What each project's pull request host and CI service last said, asked from
//! this machine whichever the project is on. See docs/design/services/reads.md.

mod ci_failures;
mod ci_note;
mod ci_page;
mod glyphs;
mod landed_pull_request;
mod marks;
mod merge_path;
pub(crate) mod merging;
mod new_pull_request;
mod opened_ci_runs;
mod page_readings;
mod pages;
mod pending_merge;
mod pull_request_feedback;
mod pull_request_note;
mod pull_request_page;
pub(crate) mod send_ci_failures;
pub(crate) mod send_pull_request;
mod wording;

use std::collections::HashMap;
use std::time::SystemTime;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_services::{BranchServices, ProjectServices, ServiceEvent, ServiceStanding};
#[cfg(test)]
use multishell_services::{
    CiRun, CiRunStatus, PullRequest, PullRequestReview, PullRequestState, ServiceState,
};

use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace_state::saved_workspace;

pub(crate) use ci_failures::{CiFailure, CiFailurePlace, ci_failures, ci_failures_offer};
pub(crate) use ci_page::{
    CiPage, ci_page, earlier_ci_runs, offers_ci_page, run_details_problem, run_history_problem,
};
pub(crate) use glyphs::{ci_run_glyph, ci_run_glyph_dimmed, merge_step_glyph, pull_request_glyph};
pub(crate) use landed_pull_request::landed_pull_request;
pub(crate) use marks::{PullRequestMark, ServiceMarks, ci_run_color};
pub(crate) use merge_path::{
    MergeAction, MergePath, MergePathEnd, MergeStep, MergeStepKind, check_name, merge_path,
    spoken_check,
};
pub(crate) use merging::{is_cancelling_auto_merge, pending_merge, perform_merge_action};
pub(crate) use new_pull_request::create_pull_request;
pub(crate) use opened_ci_runs::{
    OpenedCiRuns, close_ci_runs, is_ci_run_opened, opened_ci_runs, toggle_opened_ci_run,
};
pub(crate) use page_readings::{
    failure_report_of, forget_pages_but, hear_ci_page, hear_page, workflows_of,
};
#[cfg(test)]
pub(crate) use pages::asked_pages_for_test;
pub(crate) use pages::{
    PullRequestOffer, is_web_address, open_ci_job, open_ci_run, open_page, open_pull_request,
    pull_request_offer, trunk_or_usual,
};
pub(crate) use pending_merge::{MergeFormContent, PendingMerge, method_name};
pub(crate) use pull_request_feedback::{feedback_offer, thread_item};
pub(crate) use pull_request_page::{
    PullRequestPage, offers_pull_request_page, pull_request_notes, pull_request_page,
};
pub(crate) use wording::{
    ServiceWords, ci_status_text, run_headline, run_start_text, spoken_ci_status, state_text,
};

#[derive(Default)]
pub(crate) struct Services(HashMap<ProjectId, ProjectServices>);

impl Global for Services {}

/// What the services read from now on, each drawn as it comes.
pub(crate) fn hear_events(cx: &mut App) {
    let Some(mut events) = Hosts::take_service_events(cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            cx.update(|cx| {
                match event {
                    ServiceEvent::Services { project, services } => {
                        hear(ProjectId::new(&project), services, cx);
                    }
                    ServiceEvent::PullRequestPage { worktree, reading } => {
                        hear_page(WorktreeId::new(&worktree), reading, cx);
                    }
                    ServiceEvent::CiPage { worktree, reading } => {
                        hear_ci_page(WorktreeId::new(&worktree), reading, cx);
                    }
                }
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

pub(crate) fn hear(project: ProjectId, services: ProjectServices, cx: &mut App) {
    cx.default_global::<Services>().0.insert(project, services);
    merging::weigh_merges(cx);
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    cx.default_global::<Services>()
        .0
        .retain(|project, _| is_listed(project));
}

fn heard_of_project<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a ProjectServices> {
    cx.try_global::<Services>()?.0.get(project)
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
    ServiceWords::of(of_worktree(worktree, cx)?, SystemTime::now())
}

/// Why nothing is read of the project, for its Integrations page; `None`
/// where nothing says so.
pub(crate) fn repository_fit_caption(
    project: &ProjectId,
    integration: ServiceIntegration,
    cx: &App,
) -> Option<String> {
    let services = heard_of_project(project, cx)?;
    let state = match integration {
        ServiceIntegration::GitHub => services.pull_request_host,
        ServiceIntegration::CircleCi => services.ci_service,
    }?;
    let service = service_name(integration);
    match state.standing {
        ServiceStanding::Read => None,
        ServiceStanding::NotHosted => Some(t!("integrations-not-hosted", service = service)),
        ServiceStanding::NotConfigured => {
            Some(t!("integrations-not-configured", service = service))
        }
    }
}

fn is_turned_on(integration: ServiceIntegration, project: &ProjectId, cx: &App) -> bool {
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

#[cfg(test)]
pub(crate) fn hear_branch_for_test(worktree: &Worktree, branch: BranchServices, cx: &mut App) {
    let answered = Some(ServiceState {
        has_answered: true,
        standing: ServiceStanding::Read,
    });
    let services = ProjectServices {
        is_pull_request_host_installed: true,
        can_read_ci_runs: true,
        pull_request_host: answered,
        ci_service: answered,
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
    use std::path::Path;

    use std::collections::BTreeSet;

    use gpui::TestAppContext;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::RemoteRepository;
    use multishell_services::{
        CiJob, CiRunDetails, CiWorkflow, LastRead, PullRequestCheck, ReviewThread,
        ServiceReadFailure, ServiceReadProblem, ServiceReadSource, ThreadComment,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::workspace_state::set_store_for_test;

    pub(in crate::services) const PROJECT: &str = "/code/widgets";

    /// The app with one worktree of `PROJECT`, on `branch`, and the folder its state is saved in.
    pub(in crate::services) fn app_with_worktree_on(
        branch: Option<&str>,
    ) -> (TempDir, TestAppContext, Worktree) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = &ProjectId::new(PROJECT);
        store.add_project(repository, None);
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            repository.clone(),
            "abc".to_owned(),
        );
        worktree.branch = branch.map(str::to_owned);
        store.replace_worktrees(vec![worktree.clone()], repository, &BTreeSet::new());
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        (folder, cx, worktree)
    }

    pub(in crate::services) fn logged_out(source: ServiceReadSource) -> Option<ServiceReadProblem> {
        Some(ServiceReadProblem {
            source,
            failure: ServiceReadFailure::LoggedOut,
            answered_at: None,
        })
    }

    pub(crate) fn check(name: &str, status: CiRunStatus, is_required: bool) -> PullRequestCheck {
        PullRequestCheck {
            name: name.to_owned(),
            workflow: None,
            status,
            is_required,
            link: Some(format!("https://github.com/octocat/app/runs/{name}")),
            is_skipped: false,
            has_log: false,
        }
    }

    pub(crate) fn review_thread(path: &str) -> ReviewThread {
        ReviewThread {
            id: format!("thread on {path}"),
            path: path.to_owned(),
            line: Some(12),
            original_line: Some(10),
            is_outdated: false,
            diff_hunk: "@@ -1,2 +1,2 @@\n-let a\n+let b".to_owned(),
            text: "Guard it.".to_owned(),
            first: thread_comment("c1", "Guard it."),
            replies: Vec::new(),
        }
    }

    pub(crate) fn thread_comment(id: &str, body: &str) -> ThreadComment {
        ThreadComment {
            id: id.to_owned(),
            author: Some("octocat".to_owned()),
            body: body.to_owned(),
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
            workflows: Ok(vec![CiWorkflow {
                name: "ci".to_owned(),
                status: CiRunStatus::Failed,
                jobs,
            }])
            .into(),
            report: LastRead::default(),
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
    use std::path::Path;

    use super::*;

    fn state(standing: ServiceStanding) -> Option<ServiceState> {
        Some(ServiceState {
            has_answered: false,
            standing,
        })
    }

    #[test]
    fn the_integrations_page_says_why_a_repository_is_not_read_and_nothing_where_it_is() {
        let project = ProjectId::new("/code/widgets");
        let caption = |pull_request_host, ci_service, integration| {
            let cx = gpui::TestAppContext::single();
            cx.update(|cx| {
                let services = ProjectServices {
                    pull_request_host: state(pull_request_host),
                    ci_service: state(ci_service),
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
        let project = ProjectId::new("/code/widgets");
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
}
