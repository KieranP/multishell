mod ci_send;

use std::cell::Cell;
use std::future::pending;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::Task;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::{
    ClientError, PullRequestChecks, PullRequestPageReading, ReviewThread, ReviewThreads,
    ServiceReadFailure, ServiceStandIn,
};
use tokio::sync::oneshot;

use super::*;
use crate::git_state::set_frontmost_for_test;
use crate::handoff::handoff_state::HandoffState;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::tests::{Sending, one_comment_on};
use crate::hosts::Hosts;
use crate::services::samples::review_thread;
use crate::services::send_pull_request::fake_daemon_reads::{
    answer_page_for_test, asked_pages_for_test,
};
use crate::services::send_pull_request::tests::{
    Page, REQUIRED_BOX, THREAD_BOX, checks, log, page, page_over, to_send,
};
use crate::window_requests::MainWindow;
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";
const BOTH: PullRequestPageParts = PullRequestPageParts {
    checks: true,
    threads: true,
};
const CHECKS: PullRequestPageParts = PullRequestPageParts {
    checks: true,
    threads: false,
};
const THREADS: PullRequestPageParts = PullRequestPageParts {
    checks: false,
    threads: true,
};

type Answer = Result<ControlReply, ControlRefusal>;

fn ask(page: &mut Page, parts: PullRequestPageParts) -> Task<Answer> {
    ask_until(page, None, None, parts, pending())
}

fn ask_until(
    page: &mut Page,
    worktree: Option<String>,
    to: Option<Uuid>,
    parts: PullRequestPageParts,
    withdrawn: impl Future<Output = ()> + 'static,
) -> Task<Answer> {
    let window = page.sending.window;
    page.sending.cx.update(|cx| {
        cx.set_global(MainWindow(window));
        cx.spawn(async move |cx| {
            send_pull_request(worktree.as_deref(), to, parts, withdrawn, cx).await
        })
    })
}

fn begin(page: &mut Page, parts: PullRequestPageParts) -> Task<Answer> {
    let asking = ask(page, parts);
    page.sending.cx.run_until_parked();
    asking
}

fn answered(page: &mut Page, asking: Task<Answer>) -> Result<i64, ControlRefusal> {
    items_sent(&mut page.sending, asking)
}

fn items_sent(sending: &mut Sending, asking: Task<Answer>) -> Result<i64, ControlRefusal> {
    let reply = sending.finish(asking)?;
    if let Some(refusal) = reply.refusal {
        return Err(refusal);
    }
    let receipt: serde_json::Value = serde_json::from_str(&reply.output.unwrap()).unwrap();
    assert_eq!(
        receipt["worktree"],
        worktree_control_id(&sending.repository)
    );
    assert_eq!(receipt["agent"], "Claude Code");
    let pane = wire_uuid::text(sending.pane.uuid());
    assert_eq!(receipt["pane"], pane);
    assert_eq!(receipt.as_object().unwrap().len(), 4);
    Ok(receipt["itemCount"].as_i64().unwrap())
}

fn id() -> String {
    control_id::worktree(REPOSITORY)
}

fn nothing_checked() -> Result<i64, ControlRefusal> {
    Err(ControlRefusal::NothingToHandoff {
        page: ServicePage::PullRequest,
        id: id(),
    })
}

fn no_recipient() -> Result<i64, ControlRefusal> {
    Err(ControlRefusal::NoRecipient { id: id() })
}

fn under_way() -> Result<i64, ControlRefusal> {
    Err(ControlRefusal::HandoffUnderWay { id: id() })
}

fn show_files_page(page: &mut Page) {
    page.sending.cx.update(|cx| {
        change(cx, |store| {
            store.set_files_panel_mode(FilesPanelMode::Files)
        });
    });
    page.sending.cx.run_until_parked();
}

fn asked_pages(page: &Page) -> Vec<PullRequestPageParts> {
    page.sending.cx.read(asked_pages_for_test)
}

fn page_read_answers(page: &mut Page, reading: Result<PullRequestPageReading, ClientError>) {
    page.sending
        .cx
        .update(|cx| answer_page_for_test(reading, cx));
    page.sending.cx.run_until_parked();
}

fn checks_at(head_commit: &str) -> PullRequestChecks {
    PullRequestChecks {
        pull_request: 7,
        head_commit: head_commit.to_owned(),
        checks: Some(checks()),
        failure: None,
    }
}

fn threads_of(threads: Vec<ReviewThread>) -> ReviewThreads {
    ReviewThreads {
        pull_request: 7,
        threads: Some(threads),
        failure: None,
    }
}

#[test]
fn every_checked_item_goes_to_the_pickers_agent_and_the_keyboard_stays_where_it_was() {
    let mut page = page();
    page.sending.take_keyboard_from_pane();

    let asking = begin(&mut page, BOTH);
    page.host_answers(Ok(vec![log("error: boom")]));

    assert_eq!(answered(&mut page, asking), Ok(2));
    let note = page.note();
    assert!(note.contains("error: boom"), "{note}");
    assert!(note.contains("## src/a.rs:12"), "{note}");
    assert!(page.sending.session.echoed_through(".md ").contains("@/"));
    assert!(!page.sending.is_keyboard_in_pane());
    assert_eq!(asked_pages(&page), []);
    let again = ask(&mut page, BOTH);
    assert_eq!(answered(&mut page, again), nothing_checked());
}

#[test]
fn checks_alone_leave_the_thread_checked_and_threads_alone_the_check() {
    let mut page = page();

    let asking = begin(&mut page, CHECKS);
    page.host_answers(Ok(vec![log("boom")]));
    assert_eq!(answered(&mut page, asking), Ok(1));
    assert_eq!(page.offer(), to_send("1 to send"));
    assert!(!page.note().contains("src/a.rs"));

    page.sending.click(REQUIRED_BOX);
    let asking = ask(&mut page, THREADS);
    assert_eq!(answered(&mut page, asking), Ok(1));
    assert_eq!(page.asked(), []);
    assert_eq!(page.offer(), to_send("1 to send"));
}

#[test]
fn a_kind_with_nothing_checked_is_refused_before_a_missing_agent_is_and_clears_the_last_miss() {
    let mut page = page();
    page.close_pane();
    let with_no_agent = ask_until(&mut page, None, Some(Uuid::new_v4()), THREADS, pending());
    assert_eq!(answered(&mut page, with_no_agent), no_recipient());
    let closed = "The pane picked has closed. Pick another.";
    assert_eq!(page.miss().as_deref(), Some(closed));

    page.sending.click(THREAD_BOX);
    let asking = ask(&mut page, THREADS);

    assert_eq!(answered(&mut page, asking), nothing_checked());
    assert_eq!(page.miss(), None);
}

#[test]
fn a_pane_named_with_no_agent_is_refused_and_the_foot_says_nothing() {
    let mut page = page();
    page.sending.run_agent(None);
    let pane = page.sending.pane.uuid();

    let asking = ask_until(&mut page, None, Some(pane), BOTH, pending());

    assert_eq!(answered(&mut page, asking), no_recipient());
    assert_eq!(page.asked(), []);
    assert_eq!(page.miss(), None);
}

#[test]
fn a_worktree_with_no_pull_request_or_not_known_or_no_window_is_refused() {
    let mut page = page();
    let feature = control_id::worktree(FEATURE);
    let unknown = "w-00000000".to_owned();
    let refused = [
        (
            feature.clone(),
            ControlRefusal::NoServicePage {
                page: ServicePage::PullRequest,
                id: feature,
            },
        ),
        (unknown.clone(), ControlRefusal::NoWorktree { id: unknown }),
    ];
    for (worktree, refusal) in refused {
        let asking = ask_until(&mut page, Some(worktree), None, BOTH, pending());
        assert_eq!(answered(&mut page, asking), Err(refusal));
    }

    let asking = page.sending.cx.update(|cx| {
        cx.remove_global::<MainWindow>();
        cx.spawn(async move |cx| send_pull_request(None, None, BOTH, pending(), cx).await)
    });
    let no_window = Err(ControlRefusal::NoWindow {});
    assert_eq!(answered(&mut page, asking), no_window);
}

#[test]
fn a_second_send_is_refused_while_the_first_reads_and_one_of_threads_alone_goes_once() {
    let mut page = page();
    let first = begin(&mut page, BOTH);

    for parts in [BOTH, CHECKS] {
        let second = ask(&mut page, parts);
        assert_eq!(answered(&mut page, second), under_way());
    }
    let threads = ask(&mut page, THREADS);
    assert_eq!(answered(&mut page, threads), Ok(1));
    let reading = SendOffer::Reading("Reading 1 log".to_owned());
    assert_eq!(page.offer(), reading);
    page.host_answers(Ok(vec![log("boom")]));

    assert_eq!(answered(&mut page, first), Ok(1));
    let notes = page.sending.notes();
    assert_eq!(notes.len(), 2);
    let with_thread = notes.iter().filter(|it| {
        let note = std::fs::read_to_string(it).unwrap();
        note.contains("## src/a.rs:12")
    });
    assert_eq!(with_thread.count(), 1);
}

#[test]
fn a_thread_being_written_for_one_send_goes_in_no_other_and_the_rest_do() {
    let mut page = page();
    let threads = ask(&mut page, THREADS);
    let threads_again = ask(&mut page, THREADS);
    let both = ask(&mut page, BOTH);

    assert_eq!(answered(&mut page, threads), Ok(1));
    assert_eq!(answered(&mut page, threads_again), under_way());
    page.host_answers(Ok(vec![log("boom")]));
    assert_eq!(answered(&mut page, both), Ok(1));
    assert_eq!(page.sending.notes().len(), 2);
}

#[test]
fn a_pane_closed_or_every_box_unticked_while_the_logs_are_read_is_refused() {
    let mut unticked = page();
    let asking = begin(&mut unticked, BOTH);
    unticked.sending.click(THREAD_BOX);
    unticked.sending.click(REQUIRED_BOX);
    unticked.host_answers(Ok(vec![log("boom")]));
    assert_eq!(answered(&mut unticked, asking), nothing_checked());

    let mut closed = page();
    let asking = begin(&mut closed, BOTH);
    closed.close_pane();
    closed.host_answers(Ok(vec![log("boom")]));
    assert_eq!(answered(&mut closed, asking), no_recipient());
    assert!(closed.miss().unwrap().contains("was gone by the time"));

    for page in [unticked, closed] {
        assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    }
}

#[test]
fn off_the_page_or_in_the_background_the_checks_their_head_and_the_threads_are_read_first() {
    let in_background = |page: &mut Page| {
        page.sending
            .cx
            .update(|cx| set_frontmost_for_test(false, cx));
    };
    let on_another_worktree = |page: &mut Page| {
        page.sending.cx.update(|cx| {
            change(cx, |store| store.select_worktree(Some(Path::new(FEATURE))));
        });
        page.sending.cx.run_until_parked();
    };
    for leave in [show_files_page, in_background, on_another_worktree] {
        let mut page = page();
        leave(&mut page);

        let asking = ask_until(&mut page, Some(id()), None, BOTH, pending());
        page.sending.cx.run_until_parked();
        assert_eq!(asked_pages(&page), [BOTH]);
        assert_eq!(page.asked(), []);
        let fresh = PullRequestPageReading {
            checks: Some(checks_at("def5678")),
            threads: Some(threads_of(vec![review_thread("src/new.rs")])),
        };
        page_read_answers(&mut page, Ok(fresh));
        page.host_answers(Ok(vec![log("boom")]));

        assert_eq!(answered(&mut page, asking), Ok(2));
        let note = page.note();
        let ran_on = "This ran on def5678, not the worktree's current commit.";
        assert!(note.contains(ran_on), "{note}");
        assert!(note.contains("## src/new.rs:12"), "{note}");
        assert!(!note.contains("src/a.rs"), "{note}");
        assert_eq!(page.offer(), to_send("2 to send"));
    }
}

#[test]
fn a_second_send_is_refused_while_the_first_reads_the_page() {
    let mut page = page();
    show_files_page(&mut page);
    let first = begin(&mut page, BOTH);

    let second = ask(&mut page, BOTH);

    assert_eq!(answered(&mut page, second), under_way());
    let reading = SendOffer::Reading("Reading what to send".to_owned());
    assert_eq!(page.offer(), reading);
    page_read_answers(&mut page, Err(ClientError::Disconnected));
    assert!(answered(&mut page, first).is_err());
}

#[test]
fn a_read_that_failed_is_why_nothing_went_and_holds_back_no_other_kind() {
    let failure = || Some(ServiceReadFailure::Said("SSO required".to_owned()));
    let reason = || "SSO required".to_owned();
    let failed = || PullRequestPageReading {
        checks: Some(PullRequestChecks {
            checks: None,
            failure: failure(),
            ..checks_at("abc1234")
        }),
        threads: Some(ReviewThreads {
            threads: None,
            failure: failure(),
            ..threads_of(Vec::new())
        }),
    };
    let checks_not_read = ControlRefusal::ChecksNotRead {
        id: id(),
        reason: reason(),
    };
    let threads_not_read = ControlRefusal::ThreadsNotRead {
        id: id(),
        reason: reason(),
    };
    let mut page = page();
    show_files_page(&mut page);
    for (parts, refusal, miss) in [
        (BOTH, &checks_not_read, "Checks not read: SSO required"),
        (CHECKS, &checks_not_read, "Checks not read: SSO required"),
        (
            THREADS,
            &threads_not_read,
            "Review comments not read: SSO required",
        ),
    ] {
        let asking = begin(&mut page, parts);
        let reading = PullRequestPageReading {
            checks: failed().checks.filter(|_| parts.checks),
            threads: failed().threads.filter(|_| parts.threads),
        };
        page_read_answers(&mut page, Ok(reading));

        assert_eq!(answered(&mut page, asking), Err(refusal.clone()));
        assert_eq!(page.miss().as_deref(), Some(miss));
    }

    let asking = begin(&mut page, BOTH);
    let threads = Some(threads_of(vec![review_thread("src/a.rs")]));
    page_read_answers(
        &mut page,
        Ok(PullRequestPageReading {
            threads,
            ..failed()
        }),
    );
    assert_eq!(answered(&mut page, asking), Ok(1));
}

#[test]
fn a_page_read_whose_host_is_away_is_refused_with_what_the_connection_said() {
    let mut page = page();
    show_files_page(&mut page);

    let asking = begin(&mut page, THREADS);
    page_read_answers(&mut page, Err(ClientError::Disconnected));

    let refused = ControlRefusal::ThreadsNotRead {
        id: id(),
        reason: ClientError::Disconnected.to_string(),
    };
    assert_eq!(answered(&mut page, asking), Err(refused));
}

#[test]
fn the_page_in_view_sends_only_what_it_has_shown_and_says_why_its_own_read_failed() {
    let mut page = page();
    page.hear_answers(None, None);

    let asking = ask(&mut page, CHECKS);
    let not_read = answered(&mut page, asking);
    let is_not_read = matches!(not_read, Err(ControlRefusal::ChecksNotRead { .. }));
    assert!(is_not_read, "{not_read:?}");
    let asking = ask(&mut page, THREADS);
    let not_read = answered(&mut page, asking);
    let is_not_read = matches!(not_read, Err(ControlRefusal::ThreadsNotRead { .. }));
    assert!(is_not_read, "{not_read:?}");

    page.sending.cx.update(|cx| {
        let unread = PullRequestPageReading {
            checks: Some(checks_at("abc1234")),
            threads: None,
        };
        crate::services::hear_page(REPOSITORY.into(), unread, cx);
    });
    let asking = begin(&mut page, BOTH);
    page.host_answers(Ok(vec![log("boom")]));
    assert_eq!(answered(&mut page, asking), Ok(1));
    assert_eq!(asked_pages(&page), []);
}

fn foot_redraws(sending: &mut Sending) -> Rc<Cell<usize>> {
    let redraws = Rc::new(Cell::new(0));
    let counted = redraws.clone();
    sending.cx.update(|cx| {
        cx.observe_global::<HandoffState>(move |_| counted.set(counted.get() + 1))
            .detach();
    });
    redraws
}

#[test]
fn a_command_stopped_while_it_reads_frees_the_page_redraws_its_foot_and_pastes_nothing() {
    for is_reading_page in [true, false] {
        let mut page = page();
        if is_reading_page {
            page.sending
                .cx
                .update(|cx| set_frontmost_for_test(false, cx));
        }
        let (hang_up, hung_up) = oneshot::channel::<()>();
        let withdrawn = async move {
            let _helper_gone = hung_up.await;
        };
        let asking = ask_until(&mut page, None, None, BOTH, withdrawn);
        page.sending.cx.run_until_parked();
        assert!(matches!(page.offer(), SendOffer::Reading(_)));
        let redraws = foot_redraws(&mut page.sending);

        hang_up.send(()).unwrap();
        page.sending.cx.run_until_parked();

        assert_eq!(page.offer(), to_send("2 to send"));
        assert!(redraws.get() > 0);
        assert_eq!(page.sending.finish(asking), Ok(ControlReply::done()));
        match is_reading_page {
            true => page_read_answers(&mut page, Err(ClientError::Disconnected)),
            false => page.host_answers(Ok(vec![log("boom")])),
        }
        assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
        assert_eq!(page.miss(), None);
    }
}

#[test]
fn a_command_stopped_before_its_paste_leaves_the_item_for_the_next() {
    let mut page = page();
    let stopped = ask_until(&mut page, None, None, THREADS, std::future::ready(()));
    assert_eq!(page.sending.finish(stopped), Ok(ControlReply::done()));
    assert_eq!(page.offer(), to_send("2 to send"));

    let next = ask(&mut page, THREADS);

    assert_eq!(answered(&mut page, next), Ok(1));
    let echoed = page.sending.session.echoed_through(".md ");
    assert_eq!(echoed.matches("@/").count(), 1, "{echoed:?}");
}

#[test]
fn a_stand_in_answers_the_whole_command_with_no_gh() {
    let mut page = page();
    show_files_page(&mut page);
    let thread = json!({
        "id": "t1", "path": "stood-in.rs", "line": 3,
        "comments": [{"id": "c1", "author": "octocat", "body": "Guard it."}],
    });
    let stand_in = json!({"pullRequests": [{
        "number": 7, "title": "Seven", "state": "open", "headBranch": "feat",
        "headCommit": "abc1234", "headRepository": "octocat/app",
        "checks": [{
            "name": "stood in", "status": "failed", "isRequired": true, "log": "error: stood in",
        }],
        "threads": [thread],
    }]});
    let stand_in = ServiceStandIn::parse(&stand_in.to_string()).unwrap();
    let standing_in = page.sending.cx.update(|cx| {
        Hosts::start_for_test(cx);
        let standing_in = Hosts::stand_in_services(Some(stand_in), cx);
        cx.spawn(async move |_| standing_in.await)
    });
    page.sending.finish(standing_in);

    let asking = ask(&mut page, BOTH);

    assert_eq!(answered(&mut page, asking), Ok(2));
    let note = page.note();
    assert!(
        note.contains("## stood in\n\n    error: stood in\n"),
        "{note}"
    );
    assert!(note.contains("## stood-in.rs:3"), "{note}");
    assert_eq!((asked_pages(&page), page.asked()), (Vec::new(), Vec::new()));
}

#[test]
fn a_note_for_an_agent_on_a_host_that_is_away_is_not_left_on_this_machine() {
    let mut page = page_over(one_comment_on(Some("box"), "claude"));

    let asking = begin(&mut page, THREADS);

    let pane = page.sending.pane.uuid();
    let not_live = Err(ControlRefusal::PaneNotLive { id: pane });
    assert_eq!(answered(&mut page, asking), not_live);
    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(page.offer(), to_send("2 to send"));
}

#[test]
fn a_file_that_cannot_be_written_is_answered_by_its_alert_alone() {
    let mut page = page();
    std::fs::write(page.sending.folder.path().join("drops"), "").unwrap();

    let asking = ask(&mut page, THREADS);
    let refused = answered(&mut page, asking);

    let Err(ControlRefusal::Alert { message, .. }) = refused else {
        panic!("{refused:?}");
    };
    assert!(message.starts_with("The file the agent would read could not be written: "));
    page.sending.cx.run_until_parked();
    assert!(!page.sending.cx.has_pending_prompt());
    assert_eq!(page.miss(), None);
}
