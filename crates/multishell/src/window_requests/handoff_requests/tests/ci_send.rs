use multishell_core::model::worktree::Worktree;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{CiRunDetails, ServiceStandIn};
use multishell_test_support::scratch::physical_path;

use super::super::*;
use super::{
    Answer, FEATURE, Hosts, MainWindow, Path, PathBuf, SendOffer, Sending, Task, change,
    foot_redraws, id, items_sent, no_recipient, one_comment_on, pending,
};
use crate::files_panel::PanelPage;
use crate::git_state;
use crate::handoff::tests::one_comment_in;
use crate::scratch_project::{git, git_output};
use crate::services::ci_failures_offer;
use crate::services::samples::ci_run_details;
use crate::services::send_ci_failures::tests::{LIST_BOX, page, page_over, to_send};

fn ask(sending: &mut Sending) -> Task<Answer> {
    ask_until(sending, None, None, pending())
}

fn ask_until(
    sending: &mut Sending,
    worktree: Option<String>,
    to: Option<Uuid>,
    withdrawn: impl Future<Output = ()> + 'static,
) -> Task<Answer> {
    let window = sending.window;
    sending.cx.update(|cx| {
        cx.set_global(MainWindow(window));
        cx.spawn(async move |cx| send_ci_run(worktree.as_deref(), to, withdrawn, cx).await)
    })
}

fn nothing_to_send() -> Result<i64, ControlRefusal> {
    Err(ControlRefusal::NothingToHandoff {
        page: ServicePage::CiRuns,
        id: id(),
    })
}

#[test]
fn the_newest_runs_failures_go_to_the_pickers_agent_and_the_keyboard_stays_where_it_was() {
    let mut page = page();
    page.sending.take_keyboard_from_pane();

    let asking = ask(&mut page.sending);

    assert_eq!(items_sent(&mut page.sending, asking), Ok(3));
    let notes = page.notes();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("## ci / lint\n\n    unused import\n"));
    assert!(page.sending.session.echoed_through(".md ").contains("@/"));
    assert!(!page.sending.is_keyboard_in_pane());
    let again = ask(&mut page.sending);
    assert_eq!(items_sent(&mut page.sending, again), nothing_to_send());
}

#[test]
fn nothing_checked_or_its_jobs_not_read_is_refused_before_a_missing_agent_is() {
    let mut unchecked = page();
    unchecked.sending.run_agent(None);
    let with_no_agent = ask(&mut unchecked.sending);
    assert_eq!(
        items_sent(&mut unchecked.sending, with_no_agent),
        no_recipient()
    );
    assert_eq!(unchecked.offer(), to_send("3 to send"));
    unchecked.sending.click(LIST_BOX);

    let mut unread = page();
    unread.sending.run_agent(None);
    unread.hear_details(CiRunDetails {
        workflows: None,
        ..ci_run_details(Vec::new())
    });

    for mut page in [unchecked, unread] {
        let asking = ask(&mut page.sending);
        assert_eq!(items_sent(&mut page.sending, asking), nothing_to_send());
    }
}

#[test]
fn a_named_pane_that_has_closed_is_refused_and_said_over_the_ci_pages_foot() {
    let mut page = page();

    let asking = ask_until(&mut page.sending, None, Some(Uuid::new_v4()), pending());

    assert_eq!(items_sent(&mut page.sending, asking), no_recipient());
    let closed = "The pane picked has closed. Pick another.";
    assert_eq!(page.miss().as_deref(), Some(closed));
    assert_eq!(page.offer(), to_send("3 to send"));
}

#[test]
fn a_worktree_with_no_run_has_no_page_to_send_from() {
    let mut page = page();
    let feature = control_id::worktree(FEATURE);

    let asking = ask_until(&mut page.sending, Some(feature.clone()), None, pending());

    let no_page = ControlRefusal::NoServicePage {
        page: ServicePage::CiRuns,
        id: feature,
    };
    assert_eq!(items_sent(&mut page.sending, asking), Err(no_page));
}

#[test]
fn a_ci_send_while_another_is_under_way_has_nothing_left_to_send() {
    let mut page = page();
    let first = ask(&mut page.sending);
    let second = ask(&mut page.sending);

    assert_eq!(items_sent(&mut page.sending, first), Ok(3));
    assert_eq!(items_sent(&mut page.sending, second), nothing_to_send());
    assert_eq!(page.notes().len(), 1);
}

#[test]
fn a_ci_send_stopped_before_its_paste_frees_the_page_redraws_its_foot_and_pastes_nothing() {
    let mut page = page();
    let redraws = foot_redraws(&mut page.sending);
    let redraws_before_it_stops = redraws.clone();
    let withdrawn = async move { redraws_before_it_stops.set(0) };

    let stopped = ask_until(&mut page.sending, None, None, withdrawn);

    assert_eq!(page.sending.finish(stopped), Ok(ControlReply::done()));
    assert_eq!(page.offer(), to_send("3 to send"));
    assert!(redraws.get() > 0);
    assert_eq!(page.miss(), None);
    let next = ask(&mut page.sending);
    assert_eq!(items_sent(&mut page.sending, next), Ok(3));
    let echoed = page.sending.session.echoed_through(".md ");
    assert_eq!(echoed.matches("@/").count(), 1, "{echoed:?}");
}

#[test]
fn a_ci_note_for_an_agent_on_a_host_that_is_away_is_not_left_on_this_machine() {
    let mut page = page_over(one_comment_on(Some("box"), "claude"));

    let asking = ask(&mut page.sending);

    let pane = page.sending.pane.uuid();
    let not_live = Err(ControlRefusal::PaneNotLive { id: pane });
    assert_eq!(items_sent(&mut page.sending, asking), not_live);
    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(page.offer(), to_send("3 to send"));
}

/// A repository on `feat`, as if pushed to `octocat/app`.
fn published_repository(folder: &Path) -> PathBuf {
    let repository = physical_path(folder).unwrap().join("repo");
    std::fs::create_dir(&repository).unwrap();
    let lines: [&[&str]; 6] = [
        &["init", "-q", "-b", "feat"],
        &["commit", "-q", "--allow-empty", "-m", "first"],
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octocat/app.git",
        ],
        &["config", "branch.feat.remote", "origin"],
        &["config", "branch.feat.merge", "refs/heads/feat"],
        &["update-ref", "refs/remotes/origin/feat", "HEAD"],
    ];
    for line in lines {
        git(&repository, line);
    }
    repository
}

fn failed_run_at(commit: &str) -> ServiceStandIn {
    let stand_in = json!({"ciRuns": [{
        "id": "stood-in", "branch": "feat", "commit": commit, "status": "failed",
        "repository": "octocat/app",
        "workflows": [{
            "name": "ci", "status": "failed",
            "jobs": [{"id": "j", "name": "test", "status": "failed"}],
        }],
        "failures": [{"workflow": "ci", "job": "test", "text": "error: stood in"}],
    }]});
    ServiceStandIn::parse(&stand_in.to_string()).unwrap()
}

#[test]
fn a_stand_ins_run_is_read_by_the_page_and_sent_with_no_circleci() {
    let folder = tempfile::tempdir().unwrap();
    let repository = published_repository(folder.path());
    let commit = git_output(&repository, &["rev-parse", "HEAD"]);
    let state = StateFile::new(folder.path().join("state.json"));
    let (mut store, _) = WorkspaceStore::restored_from(state);
    store.add_project(&repository, None);
    let mut worktree = Worktree::new(&repository, repository.clone(), "feat".to_owned());
    worktree.branch = Some("feat".to_owned());
    store.replace_worktrees(vec![worktree], &repository, &Default::default());
    let mut sending = one_comment_in(repository.clone(), folder, store, "claude");
    let standing_in = sending.cx.update(|cx| {
        Hosts::start_for_test(cx);
        let standing_in = Hosts::stand_in_services(Some(failed_run_at(&commit)), cx);
        cx.spawn(async move |_| standing_in.await)
    });
    sending.finish(standing_in);
    sending.cx.update(|cx| {
        change(cx, |store| {
            store.set_files_panel_mode(PanelPage::CiRuns.mode())
        });
        git_state::start(true, cx);
    });
    sending.until(|it| {
        let offer = it.cx.read(|cx| ci_failures_offer(&repository, cx));
        offer == SendOffer::ToSend(Some("1 to send".to_owned()))
    });

    let asking = ask(&mut sending);

    assert_eq!(items_sent(&mut sending, asking), Ok(1));
    let note = std::fs::read_to_string(&sending.notes()[0]).unwrap();
    assert!(
        note.contains("## ci / test\n\n    error: stood in\n"),
        "{note}"
    );
}
