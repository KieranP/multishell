//! Services as the tests have them answer, and the app hearing them.

use std::collections::BTreeSet;
use std::path::Path;

use gpui::{App, TestAppContext};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::RemoteRepository;
use multishell_services::{
    BranchServices, CiFailureExcerpt, CiFailureReport, CiJob, CiRun, CiRunDetails, CiRunStatus,
    CiWorkflow, LastRead, ProjectServices, PullRequest, PullRequestCheck, PullRequestReview,
    PullRequestState, ReviewThread, ServiceReadFailure, ServiceReadProblem, ServiceReadSource,
    ServiceStanding, ServiceState, ThreadComment,
};
use tempfile::TempDir;

use super::{EVERY_TOOL, hear, hear_tools};
use crate::workspace_state::{
    add_project_with_worktree_for_test, change, empty_store_for_test, listed_worktree,
    saved_workspace, set_store_for_test,
};

pub(super) const PROJECT: &str = "/code/widgets";

pub(super) const ANSWERED: ServiceState = ServiceState {
    has_answered: true,
    standing: ServiceStanding::Read,
};

/// The app with one worktree of `PROJECT`, and the folder its state is saved in.
pub(super) struct Project {
    pub(super) cx: TestAppContext,
    pub(super) worktree: Worktree,
    _folder: TempDir,
}

impl Project {
    pub(super) fn on(branch: Option<&str>) -> Project {
        let (_folder, mut store) = empty_store_for_test();
        let repository = &ProjectId::new(PROJECT);
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            repository.clone(),
            "abc".to_owned(),
        );
        worktree.branch = branch.map(str::to_owned);
        add_project_with_worktree_for_test(&mut store, worktree.clone());
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        Project {
            cx,
            worktree,
            _folder,
        }
    }

    pub(super) fn hear(&self, of_project: ProjectServices, of_branch: BranchServices) {
        self.cx
            .update(|cx| hear_of_branch(&self.worktree, of_project, of_branch, cx));
    }
}

/// `of_project` with `of_branch` as what the worktree's branch has.
fn hear_of_branch(
    worktree: &Worktree,
    of_project: ProjectServices,
    of_branch: BranchServices,
    cx: &mut App,
) {
    let branch = worktree.branch.clone();
    let services = ProjectServices {
        branches: branch.map(|it| (it, of_branch)).into_iter().collect(),
        ..of_project
    };
    hear(worktree.project_id.clone(), services, cx);
}

pub(crate) fn hear_branch_for_test(worktree: &Worktree, branch: BranchServices, cx: &mut App) {
    hear_tools(EVERY_TOOL, cx);
    let answered = ProjectServices {
        pull_request_host: Some(ANSWERED),
        ci_service: Some(ANSWERED),
        ..ProjectServices::default()
    };
    hear_of_branch(worktree, answered, branch, cx);
}

/// The saved `worktree`, put on `branch` with what the services have of it.
pub(crate) fn put_on_branch_for_test(
    worktree: &WorktreeId,
    branch: &str,
    services: BranchServices,
    cx: &mut App,
) {
    let mut worktree = listed_worktree(worktree, cx).unwrap().clone();
    let project = worktree.project_id.clone();
    worktree.branch = Some(branch.to_owned());
    hear_branch_for_test(&worktree, services, cx);
    let mut listed = saved_workspace(cx).unwrap().worktrees.clone();
    listed.retain(|it| it.project_id == project);
    let saved = listed.iter_mut().find(|it| it.id() == worktree.id());
    *saved.unwrap() = worktree;
    change(cx, |store| {
        store.replace_worktrees(listed, &project, &BTreeSet::new());
    });
}

pub(super) fn logged_out(source: ServiceReadSource) -> Option<ServiceReadProblem> {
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

pub(super) fn thread_comment(id: &str, body: &str) -> ThreadComment {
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

/// One the report files under no workflow.
pub(crate) fn excerpt(job: Option<&str>, text: &str, cut_lines: usize) -> CiFailureExcerpt {
    CiFailureExcerpt {
        workflow: None,
        job: job.map(str::to_owned),
        text: text.to_owned(),
        cut_lines,
    }
}

/// Of each job named and what it printed, the run's own output under `None`.
pub(super) fn ci_failure_report(excerpts: &[(Option<&str>, &str)]) -> CiFailureReport {
    let uncut = |(job, text): &(Option<&str>, &str)| excerpt(*job, text, 0);
    CiFailureReport {
        excerpts: excerpts.iter().map(uncut).collect(),
        is_cut_short: false,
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
