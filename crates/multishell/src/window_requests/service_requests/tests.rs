use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::{
    BranchServices, CiRunStatus, ProjectServices, PullRequestState, PullRequestWrite,
    PullRequestWriteEnd,
};
use serde_json::json;

use super::*;
use crate::git_state;
use crate::platform::opened_urls_for_test;
use crate::scratch_project::{Scratch, git, scratch};
use crate::services::samples;
use crate::window_requests::MainWindow;
use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";

fn heard_of_feature(services: BranchServices, cx: &mut App) {
    change(cx, |store| {
        store.select_worktree(Some(Path::new(REPOSITORY)));
        store.set_shows_files_panel(false);
    });
    let branch = saved_workspace(cx)
        .and_then(|it| it.worktree(Path::new(FEATURE))?.branch.clone())
        .unwrap_or_default();
    let heard = ProjectServices {
        branches: [(branch, services)].into(),
        ..ProjectServices::default()
    };
    services::hear(PathBuf::from(REPOSITORY), heard, cx);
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
        let is_feature = worktree.id() == Path::new(FEATURE);
        worktree.branch = Some(if is_feature { "feat" } else { "main" }.to_owned());
    }
    store.replace_worktrees(listed, Path::new(REPOSITORY), &Default::default());
    let (cx, window) = window_over(store);
    cx.update(|cx| {
        cx.set_global(MainWindow(window));
        heard_of_feature(services, cx);
    });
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

fn feature_id() -> String {
    control_id::worktree(FEATURE)
}

#[test]
fn a_page_is_shown_as_the_rows_glyph_shows_it_selecting_the_worktree() {
    let (_folder, cx) = window_with(only_a_run());

    cx.update(|cx| {
        let reply = show_page(ServicePage::CiRuns, Some(&feature_id()), cx);

        assert_eq!(reply, ControlReply::done());
        let selected = Some(PathBuf::from(FEATURE));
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
            ControlReply::refused(ControlRefusal::NoServicePage { page, id })
        };
        assert_eq!(of_feature, refused(ServicePage::PullRequest, FEATURE));
        assert_eq!(in_view, refused(ServicePage::CiRuns, REPOSITORY));
        assert_eq!(shown(cx), before);
    });
}

#[test]
fn an_unknown_worktree_is_said_before_a_shut_window_and_that_before_a_missing_run() {
    let (_folder, cx) = window_with(BranchServices::default());

    cx.update(|cx| {
        cx.remove_global::<MainWindow>();
        let unknown = show_page(ServicePage::CiRuns, Some("w-00000000"), cx);
        let shut = show_page(ServicePage::CiRuns, Some(&feature_id()), cx);

        let id = "w-00000000".to_owned();
        assert_eq!(
            unknown,
            ControlReply::refused(ControlRefusal::NoWorktree { id })
        );
        assert_eq!(shut, ControlReply::refused(ControlRefusal::NoWindow {}));
    });
}

#[test]
fn with_no_worktree_named_or_in_view_there_is_no_page() {
    let (_folder, cx) = window_with(only_a_run());

    cx.update(|cx| {
        change(cx, |store| store.select_worktree(None));
        let reply = show_page(ServicePage::CiRuns, None, cx);

        assert_eq!(
            reply,
            ControlReply::refused(ControlRefusal::NothingInView {})
        );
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
    let repository = scratch.repository.clone();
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
    let window = show_window_in(&mut scratch.cx);
    scratch.cx.update(|cx| {
        cx.set_global(MainWindow(window));
        git_state::start(true, cx);
    });
    let heard = repository.clone();
    scratch.until(|cx| cx.update(|cx| branch_services(&heard, cx).is_some()));
    scratch
}

fn branch_services(repository: &Path, cx: &App) -> Option<BranchServices> {
    let worktree = saved_workspace(cx)?.worktree(repository)?;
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
        let client = Hosts::client(None, cx).unwrap();
        let url = "https://github.com/octocat/app/pull/70".to_owned();
        let write = PullRequestWrite::CancelAutoMerge;
        let writing = client.write_to_pull_request(repository.clone(), url, write);
        services::open_pull_request(&repository, cx);
        services::open_ci_run(&repository, cx);
        cx.spawn(async move |_| writing.await)
    });
    let cancelled = scratch.finish(cancel).unwrap();
    let cleared = change_tools(None, &mut scratch);

    assert_eq!(standing_in.pull_request.unwrap().number, 70);
    assert_eq!(standing_in.ci_run.unwrap().id, "r");
    assert_eq!(page, ControlReply::done());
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
        let shows = |page, cx: &mut App| show_page(page, Some(&feature_id()), cx).refusal.is_none();
        assert!(shows(ServicePage::PullRequest, cx));
        assert!(!shows(ServicePage::CiRuns, cx));
    });
}
