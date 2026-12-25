use multishell_core::model::project::ProjectId;
use std::path::Path;

use gpui::TestAppContext;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_platform::opened_urls_for_test;
use multishell_services::{
    BranchServices, CiRunStatus, ProjectServices, PullRequestState, PullRequestWrite,
    PullRequestWriteEnd,
};
use serde_json::json;

use super::*;
use crate::git_state;
use crate::hosts::place_of_project;
use crate::scratch_project::{Scratch, git, scratch};
use crate::services::samples;
use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";

fn heard_of_feature(services: BranchServices, cx: &mut App) {
    change(cx, |store| {
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        store.set_shows_files_panel(false);
    });
    let branch = saved_workspace(cx)
        .and_then(|it| it.worktree(&WorktreeId::new(FEATURE))?.branch.clone())
        .unwrap_or_default();
    let heard = ProjectServices {
        branches: [(branch, services)].into(),
        ..ProjectServices::default()
    };
    services::hear(ProjectId::new(REPOSITORY), heard, cx);
}

fn only_a_run() -> BranchServices {
    BranchServices {
        ci_run: Some(samples::ci_run("abc1234", CiRunStatus::Failed)),
        ..BranchServices::default()
    }
}

/// `feature` on a branch of its own, `services` heard of it, the repository in
/// view and the panel shut.
fn window_with(services: BranchServices) -> (tempfile::TempDir, TestAppContext) {
    let (folder, mut store) = store_with_one_project();
    let mut listed: Vec<_> = store.workspace().worktrees.clone();
    for worktree in &mut listed {
        let is_feature = worktree.folder() == Path::new(FEATURE);
        worktree.branch = Some(if is_feature { "feat" } else { "main" }.to_owned());
    }
    store.replace_worktrees(listed, &ProjectId::new(REPOSITORY), &Default::default());
    let (cx, _window) = window_over(store);
    cx.update(|cx| heard_of_feature(services, cx));
    (folder, cx)
}

fn shown(cx: &App) -> (Option<WorktreeId>, bool, FilesPanelMode) {
    let workspace = saved_workspace(cx).unwrap();
    (
        workspace.selected_worktree_id.clone(),
        workspace.shows_files_panel,
        workspace.files_panel_mode,
    )
}

fn feature_id() -> WorktreeControlId {
    control_id::worktree(FEATURE)
}

#[test]
fn a_page_is_shown_as_the_rows_glyph_shows_it_selecting_the_worktree() {
    let (_folder, cx) = window_with(only_a_run());

    cx.update(|cx| {
        let reply = show_page(ServicePage::CiRuns, Some(&feature_id()), cx);

        assert_eq!(reply, Ok(()));
        let selected = Some(WorktreeId::new(FEATURE));
        assert_eq!(shown(cx), (selected, true, FilesPanelMode::CiRuns));
    });
}

#[test]
fn a_page_the_row_has_no_glyph_for_is_refused_and_moves_nothing() {
    let (_folder, cx) = window_with(only_a_run());

    cx.update(|cx| {
        let before = shown(cx);
        let of_feature = show_page(ServicePage::PullRequest, Some(&feature_id()), cx);
        let in_view = show_page(ServicePage::CiRuns, None, cx);

        let refused = |page, worktree: &str| {
            let id = control_id::worktree(worktree);
            Err(ControlRefusal::NoServicePage { page, id })
        };
        assert_eq!(of_feature, refused(ServicePage::PullRequest, FEATURE));
        assert_eq!(in_view, refused(ServicePage::CiRuns, REPOSITORY));
        assert_eq!(shown(cx), before);
    });
}

#[test]
fn an_unknown_worktree_is_said_before_a_shut_window_and_that_before_a_missing_run() {
    let (_folder, mut cx) = window_with(BranchServices::default());
    let window = cx.read(workspace_window).unwrap();
    window
        .update(&mut cx, |_, window, _| window.remove_window())
        .unwrap();

    cx.update(|cx| {
        let unknown = show_page(ServicePage::CiRuns, Some(&"w-00000000".into()), cx);
        let shut = show_page(ServicePage::CiRuns, Some(&feature_id()), cx);

        let id = "w-00000000".into();
        assert_eq!(unknown, Err(ControlRefusal::NoWorktree { id }));
        assert_eq!(shut, Err(ControlRefusal::NoWindow {}));
    });
}

#[test]
fn with_no_worktree_named_or_in_view_there_is_no_page() {
    let (_folder, cx) = window_with(only_a_run());

    cx.update(|cx| {
        change(cx, |store| store.select_worktree(None));
        let reply = show_page(ServicePage::CiRuns, None, cx);

        assert_eq!(reply, Err(ControlRefusal::NothingInView {}));
    });
}

fn stand_in_json() -> String {
    json!({
        "pullRequests": [{
            "number": 70, "title": "Stood in", "state": "open", "headBranch": "main",
            "headCommit": "abc123", "headRepository": "octocat/app",
        }],
        "ciRuns": [{"id": "r", "branch": "main", "commit": "abc123", "status": "failed"}],
    })
    .to_string()
}

/// Its trunk pushed to a hosted `origin`, scanned, with the app watching it.
fn watched_project() -> Scratch {
    let mut scratch = scratch();
    let repository = WorktreeId::new(&scratch.repository);
    let origin = "https://github.com/octocat/app.git";
    git(&repository, &["remote", "add", "origin", origin]);
    git(&repository, &["config", "branch.main.remote", "origin"]);
    git(
        &repository,
        &["config", "branch.main.merge", "refs/heads/main"],
    );
    git(
        &repository,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    scratch.cx.update(|cx| {
        change(cx, |store| store.select_worktree(Some(&repository)));
    });
    show_window_in(&mut scratch.cx);
    scratch.cx.update(|cx| git_state::start(true, cx));
    let heard = repository.clone();
    scratch.until(|cx| cx.update(|cx| branch_services(&heard, cx).is_some()));
    scratch
}

fn branch_services(repository: &Path, cx: &App) -> Option<BranchServices> {
    let worktree = saved_workspace(cx)?.worktree(&WorktreeId::new(repository))?;
    services::of_worktree(worktree, cx).cloned()
}

fn change_tools(json: Option<&str>, scratch: &mut Scratch) -> BranchServices {
    let reading = scratch
        .cx
        .update(|cx| change_what_answers(json, cx).map(|it| cx.spawn(async move |_| it.await)));
    scratch.finish(reading.unwrap());
    let repository = scratch.repository.clone();
    scratch
        .cx
        .update(|cx| branch_services(&repository, cx).unwrap())
}

#[test]
fn a_stand_in_shows_by_its_reply_takes_a_merge_and_is_gone_by_the_clears() {
    let mut scratch = watched_project();
    let repository = scratch.repository.clone();

    let standing_in = change_tools(Some(&stand_in_json()), &mut scratch);
    let page = scratch
        .cx
        .update(|cx| show_page(ServicePage::PullRequest, None, cx));
    let cancel = scratch.cx.update(|cx| {
        let services = Hosts::services(cx).unwrap();
        let url = "https://github.com/octocat/app/pull/70".to_owned();
        let write = PullRequestWrite::CancelAutoMerge;
        let place = place_of_project(&ProjectId::new(&repository), cx).unwrap();
        let writing = services.write_to_pull_request(place, url, write);
        services::open_pull_request(&WorktreeId::new(&repository), cx);
        services::open_ci_run(&WorktreeId::new(&repository), cx);
        cx.spawn(async move |_| writing.await)
    });
    let cancelled = scratch.finish(cancel);
    let cleared = change_tools(None, &mut scratch);

    assert_eq!(standing_in.pull_request.unwrap().number, 70);
    assert_eq!(standing_in.ci_run.unwrap().id, "r");
    assert_eq!(page, Ok(()));
    assert!(matches!(cancelled, PullRequestWriteEnd::Accepted(_)));
    scratch.cx.update(|cx| {
        assert!(opened_urls_for_test(cx).is_empty());
        assert!(services::asked_pages_for_test(cx).is_empty());
        assert!(!Hosts::are_services_stood_in_for(cx));
    });
    assert_eq!((cleared.pull_request, cleared.ci_run), (None, None));
}

#[test]
fn an_unreadable_stand_in_is_refused_naming_where_and_the_one_set_stays() {
    let mut scratch = watched_project();
    change_tools(Some(&stand_in_json()), &mut scratch);

    let refusal = scratch.cx.update(|cx| {
        let unreadable = r#"{"ciRuns": [{"id": "r"}]}"#;
        change_what_answers(Some(unreadable), cx).err().unwrap()
    });

    let ControlRefusal::ServiceStandInUnreadable { reason } = refusal else {
        panic!("{refusal:?}");
    };
    assert!(reason.starts_with("at ciRuns.0."), "{reason}");
    assert!(scratch.cx.update(|cx| Hosts::are_services_stood_in_for(cx)));
}

#[test]
fn an_open_merged_pull_request_page_is_offered_for_its_glyph_alone() {
    let merged = BranchServices {
        pull_request: Some(samples::pull_request(7, PullRequestState::Merged)),
        ..BranchServices::default()
    };
    let (_folder, cx) = window_with(merged);

    cx.update(|cx| {
        let shows = |page, cx: &mut App| show_page(page, Some(&feature_id()), cx).is_ok();
        assert!(shows(ServicePage::PullRequest, cx));
        assert!(!shows(ServicePage::CiRuns, cx));
    });
}
