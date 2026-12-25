use multishell_core::model::project::ProjectId;
use std::future::pending;
use std::path::PathBuf;

use multishell_core::shared::id::PaneId;
use multishell_services::{
    BranchServices, CiRunStatus, PullRequest, PullRequestChecks, PullRequestPageReading,
    PullRequestState, ReviewThread, ReviewThreads,
};
use multishell_ui::nodes_for_test::SpokenNodes;

use super::fake_gh_reads::{answer_logs_for_test, asked_logs_for_test};
use super::*;
use crate::git_state::set_frontmost_for_test;
use crate::handoff::choices::ItemState;
use crate::handoff::handoff_state::{forget_handoffs_but, miss_on};
use crate::handoff::send_foot::SendOffer;
use crate::handoff::tests::{Sending, one_comment_for};
use crate::handoff::worktree_choices::change_choices;
use crate::services::samples::{check, pull_request, review_thread, thread_comment};
use crate::services::{feedback_offer, hear_branch_for_test, hear_page, thread_item};
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";
const CHECKS_BOX: &str = "merge-step-box 1";
const THREADS_BOX: &str = "merge-step-box 2";
pub(crate) const REQUIRED_BOX: &str = "merge-check-box 1";
const OPTIONAL_BOX: &str = "merge-check-box 2";
pub(crate) const THREAD_BOX: &str = "merge-thread-box 0";

pub(crate) struct Page {
    pub(crate) sending: Sending,
    pub(crate) shown: PullRequest,
    local_tip: String,
}

/// The page of an open pull request with a passed check, a required and an
/// optional failed one, and a thread, its worktree's pane running Claude Code.
pub(crate) fn page() -> Page {
    page_over(one_comment_for("claude"))
}

pub(crate) fn page_over(sending: Sending) -> Page {
    let mut page = Page {
        sending,
        shown: pull_request(7, PullRequestState::Open),
        local_tip: "abc1234".to_owned(),
    };
    page.sending.cx.update(|cx| {
        set_frontmost_for_test(true, cx);
        change(cx, |store| {
            store.set_files_panel_mode(PanelPage::PullRequest.mode());
        });
    });
    page.hear_list();
    page.hear(checks(), vec![review_thread("src/a.rs")]);
    page
}

pub(crate) fn checks() -> Vec<PullRequestCheck> {
    let test = PullRequestCheck {
        has_log: true,
        ..check("test", CiRunStatus::Failed, true)
    };
    let danger = check("danger", CiRunStatus::Failed, false);
    vec![check("build", CiRunStatus::Passed, true), test, danger]
}

pub(crate) fn log(text: &str) -> CheckLog {
    CheckLog::Read {
        text: text.to_owned(),
        cut_lines: 0,
    }
}

impl Page {
    fn hear_list(&mut self) {
        let services = BranchServices {
            pull_request: Some(self.shown.clone()),
            local_tip: Some(self.local_tip.clone()),
            ..BranchServices::default()
        };
        self.sending.cx.update(|cx| {
            let mut worktrees = saved_workspace(cx).unwrap().worktrees.clone();
            let listed = worktrees.iter_mut().find(|it| it.id() == &worktree());
            let listed = listed.unwrap();
            listed.branch = Some("feat".to_owned());
            hear_branch_for_test(listed, services, cx);
            change(cx, |store| {
                store.replace_worktrees(
                    worktrees,
                    &ProjectId::new(worktree()),
                    &Default::default(),
                );
            });
            cx.refresh_windows();
        });
        self.sending.cx.run_until_parked();
    }

    pub(crate) fn hear(&mut self, checks: Vec<PullRequestCheck>, threads: Vec<ReviewThread>) {
        self.hear_answers(Some(checks), Some(threads));
    }

    pub(crate) fn hear_answers(
        &mut self,
        checks: Option<Vec<PullRequestCheck>>,
        threads: Option<Vec<ReviewThread>>,
    ) {
        let refused = || ServiceReadFailure::TimedOut;
        let reading = PullRequestPageReading {
            checks: Some(PullRequestChecks {
                pull_request: self.shown.number,
                head_commit: self.shown.head_commit.clone(),
                checks: checks.ok_or_else(refused).into(),
            }),
            threads: Some(ReviewThreads {
                pull_request: self.shown.number,
                threads: threads.ok_or_else(refused).into(),
            }),
        };
        self.sending.cx.update(|cx| {
            hear_page(worktree(), reading, cx);
            cx.refresh_windows();
        });
        self.sending.cx.run_until_parked();
    }

    pub(crate) fn offer(&self) -> SendOffer {
        self.sending.cx.read(|cx| feedback_offer(&worktree(), cx))
    }

    pub(crate) fn miss(&self) -> Option<String> {
        self.sending
            .cx
            .read(|cx| miss_on(PAGE, &worktree(), cx).map(str::to_owned))
    }

    fn spoken(&self) -> SpokenNodes {
        SpokenNodes::of(&mut self.sending.visual())
    }

    /// Whether each box is checked, as a screen reader is told.
    fn toggled(&self, label: &str) -> String {
        self.spoken().labelled(label)[0].toggled.clone()
    }

    pub(crate) fn asked(&self) -> Vec<(String, Vec<String>)> {
        self.sending.cx.read(asked_logs_for_test)
    }

    fn press_send(&mut self) {
        self.sending.click("send-foot-send");
        self.sending.cx.run_until_parked();
    }

    pub(crate) fn host_answers(&mut self, answer: Vec<CheckLog>) {
        self.sending
            .cx
            .update(|cx| answer_logs_for_test(answer, cx));
        self.sending.cx.run_until_parked();
    }

    fn until_sent_or_missed(&mut self) {
        self.sending.until(|it| {
            it.cx
                .read(|cx| !matches!(feedback_offer(&worktree(), cx), SendOffer::Reading(_)))
        });
    }

    pub(crate) fn note(&self) -> String {
        let notes = self.sending.notes();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].ends_with("pr-7-feat.md"), "{notes:?}");
        std::fs::read_to_string(&notes[0]).unwrap()
    }

    pub(crate) fn close_pane(&mut self) {
        let pane: PaneId = self.sending.pane;
        self.sending
            .cx
            .update(|cx| change(cx, |store| store.close_session(pane)));
        self.sending.cx.run_until_parked();
    }
}

fn worktree() -> WorktreeId {
    WorktreeId::new(REPOSITORY)
}

fn sent_to(recipient: HandoffRecipient) -> PullRequestSend {
    PullRequestSend {
        worktree: worktree(),
        target: SendTarget::Drawn(recipient),
        parts: BOTH_PARTS,
        takes_keyboard: true,
    }
}

pub(crate) fn to_send(words: &str) -> SendOffer {
    SendOffer::ToSend(Some(words.to_owned()))
}

#[test]
fn a_required_failing_check_and_a_thread_start_checked_and_an_optional_one_does_not() {
    let page = page();

    assert_eq!(page.offer(), to_send("2 to send"));
    assert_eq!(page.toggled("Send test"), "True");
    assert_eq!(page.toggled("Send danger"), "False");
    assert_eq!(page.toggled("Send src/a.rs:12"), "True");
    assert_eq!(page.toggled("Send every failing check"), "Mixed");
    assert_eq!(page.toggled("Send every unresolved comment"), "True");
    assert!(page.spoken().labelled("Send build").is_empty());
    assert_eq!(page.spoken().labelled("Send, 2 to send").len(), 1);
}

#[test]
fn a_click_on_a_box_changes_it_alone_and_opens_no_page() {
    let page = page();
    let opened = |page: &Page| {
        page.sending
            .cx
            .read(multishell_platform::opened_urls_for_test)
    };

    page.sending.click(OPTIONAL_BOX);
    page.sending.click(THREAD_BOX);

    assert_eq!(opened(&page), Vec::<String>::new());
    assert_eq!(page.toggled("Send danger"), "True");
    assert_eq!(page.toggled("Send src/a.rs:12"), "False");
    assert_eq!(page.toggled("Send every failing check"), "True");
    let spoken = page.spoken();
    for both in ["danger, failed", "Send danger"] {
        assert_eq!(spoken.labelled(both)[0].actions, ["Click"], "{both}");
    }
    page.sending.click("merge-check 2");
    assert_eq!(opened(&page).len(), 1);
}

#[test]
fn a_steps_box_checks_every_item_under_it_then_none() {
    let page = page();

    page.sending.click(CHECKS_BOX);
    assert_eq!(page.offer(), to_send("3 to send"));
    page.sending.click(CHECKS_BOX);
    page.sending.click(THREADS_BOX);

    assert_eq!(page.offer(), SendOffer::ToSend(None));
    assert_eq!(page.toggled("Send every failing check"), "False");
    page.sending.click("send-foot-send");
    assert_eq!(page.asked(), []);
    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
}

#[test]
fn a_collapsed_list_says_how_many_it_would_send_until_none_is_checked() {
    let page = page();
    let says = |page: &Page, text: &str| page.spoken().values("Label").contains(&text);
    let open = "1 of 2 required passed, 1 failing. 1 optional failed";
    let collapsed = format!("{open}. 1 to send");
    assert!(says(&page, open));

    page.sending.click("merge-path-checks");
    assert!(says(&page, &collapsed));
    page.sending.click("merge-path-threads");
    assert!(says(&page, "1 unresolved. 1 to send"));

    page.sending.click(THREADS_BOX);
    assert!(says(&page, "1 unresolved"));
}

#[test]
fn the_required_tags_stay_in_one_column_whether_a_row_can_be_sent_or_not() {
    let page = page();
    let mut visual = page.sending.visual();

    let passed = visual.debug_bounds("merge-check 0").unwrap();
    let failed = visual.debug_bounds("merge-check 1").unwrap();

    assert_eq!(passed.right(), failed.right());
    let drawn = visual.debug_bounds(REQUIRED_BOX).unwrap();
    assert!(drawn.left() >= failed.right());
}

#[test]
fn send_reads_the_logs_then_marks_each_item_sent_until_its_mark_is_clicked() {
    let mut page = page();

    page.press_send();

    let reading = SendOffer::Reading("Reading 1 log".to_owned());
    assert_eq!(page.offer(), reading);
    assert!(page.spoken().values("Label").contains(&"Reading 1 log"));
    let asked = (page.shown.url.clone(), vec!["test".to_owned()]);
    assert_eq!(page.asked(), [asked]);
    page.host_answers(vec![log("error: boom")]);
    page.until_sent_or_missed();

    let note = page.note();
    assert!(note.contains("## test\n\n    error: boom\n"), "{note}");
    assert!(note.contains("## src/a.rs:12"), "{note}");
    assert!(!note.contains("danger"), "{note}");
    assert!(
        !note.contains("not the worktree's current commit"),
        "{note}"
    );
    assert!(page.sending.session.echoed_through(".md ").contains("@/"));
    let summary = "2 items sent to Claude Code";
    assert_eq!(page.offer(), SendOffer::Sent(summary.to_owned()));
    let spoken = page.spoken();
    let marks = spoken.labelled("Sent to Claude Code");
    assert_eq!(marks.len(), 2);
    assert_eq!(marks[0].description, "Click to send it again");
    assert!(spoken.labelled("Send every unresolved comment").is_empty());
    assert_eq!(page.toggled("Send every failing check"), "False");

    page.sending.click(THREAD_BOX);

    assert_eq!(page.offer(), to_send("1 to send"));
    assert_eq!(page.toggled("Send src/a.rs:12"), "True");
}

#[test]
fn a_second_press_while_the_logs_are_read_sends_nothing_twice() {
    let mut page = page();
    page.press_send();
    let recipient = page.sending.recipient();
    let second = page
        .sending
        .window
        .update(&mut page.sending.cx, |workspace, window, cx| {
            workspace.send_pull_request_feedback(sent_to(recipient), pending(), window, cx)
        })
        .unwrap();

    assert_eq!(page.sending.finish(second), Err(NotSent::AlreadySending));
    page.press_send();
    assert_eq!(page.asked().len(), 1);

    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();
    assert_eq!(page.sending.notes().len(), 1);
}

#[test]
fn a_send_of_threads_alone_is_claimed_until_its_note_is_pasted() {
    let mut page = page();
    page.sending.click(REQUIRED_BOX);
    let begin = |page: &mut Page| {
        let recipient = page.sending.recipient();
        page.sending
            .window
            .update(&mut page.sending.cx, |workspace, window, cx| {
                workspace.send_pull_request_feedback(sent_to(recipient), pending(), window, cx)
            })
            .unwrap()
    };

    let first = begin(&mut page);
    let reading = SendOffer::Reading("Reading what to send".to_owned());
    assert_eq!(page.offer(), reading);
    let second = begin(&mut page);

    assert_eq!(page.sending.finish(second), Err(NotSent::AlreadySending));
    assert_eq!(page.sending.finish(first).unwrap().item_count, 1);
    assert_eq!(page.asked(), []);
    assert_eq!(page.sending.notes().len(), 1);
}

#[test]
fn a_send_that_is_stopped_lets_the_next_one_go() {
    let mut page = page();
    let recipient = page.sending.recipient();
    let stopped = page
        .sending
        .window
        .update(&mut page.sending.cx, |workspace, window, cx| {
            workspace.send_pull_request_feedback(sent_to(recipient), pending(), window, cx)
        })
        .unwrap();
    page.sending.cx.run_until_parked();
    assert_eq!(page.asked().len(), 1);

    drop(stopped);
    page.host_answers(vec![log("boom")]);

    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(page.offer(), to_send("2 to send"));
}

#[test]
fn a_box_unticked_while_the_logs_are_read_is_not_sent() {
    let mut page = page();
    page.press_send();

    page.sending.click(THREAD_BOX);
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    let note = page.note();
    assert!(
        note.contains("boom") && !note.contains("src/a.rs"),
        "{note}"
    );
    assert_eq!(page.toggled("Send src/a.rs:12"), "False");
    let summary = "1 item sent to Claude Code";
    assert_eq!(page.offer(), SendOffer::Sent(summary.to_owned()));
}

#[test]
fn every_box_unticked_while_the_logs_are_read_sends_nothing() {
    let mut page = page();
    page.press_send();

    page.sending.click(THREAD_BOX);
    page.sending.click(REQUIRED_BOX);
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(page.miss(), None);
    assert_eq!(page.offer(), SendOffer::ToSend(None));
}

#[test]
fn a_push_while_the_logs_are_read_leaves_the_checks_the_send_began_with() {
    let mut page = page();
    page.press_send();

    page.shown.head_commit = "def5678".to_owned();
    page.local_tip = "def5678".to_owned();
    page.hear_list();
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    let note = page.note();
    assert!(note.contains("boom"), "{note}");
    let warning = "This ran on abc1234, not the worktree's current commit.";
    assert!(note.contains(warning), "{note}");
    page.hear(checks(), vec![review_thread("src/a.rs")]);
    assert_eq!(page.toggled("Send test"), "True");
    assert_eq!(page.offer(), to_send("1 to send"));
}

#[test]
fn a_thread_resolved_while_the_logs_are_read_is_still_sent() {
    let mut page = page();
    page.press_send();

    page.hear(checks(), Vec::new());
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    assert!(page.note().contains("## src/a.rs:12"));
}

#[test]
fn a_pane_closed_while_the_logs_are_read_gets_nothing_and_the_foot_says_so() {
    let mut page = page();
    page.press_send();

    page.close_pane();
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    let gone = "Claude Code was gone by the time the logs were read. Nothing was sent.";
    assert_eq!(page.miss().as_deref(), Some(gone));
    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(page.offer(), to_send("2 to send"));
}

#[test]
fn a_pane_closed_since_the_picker_drew_is_sent_nothing_and_no_log_is_read() {
    let mut page = page();
    let recipient = page.sending.recipient();
    page.close_pane();

    let task = page
        .sending
        .window
        .update(&mut page.sending.cx, |workspace, window, cx| {
            workspace.send_pull_request_feedback(sent_to(recipient), pending(), window, cx)
        })
        .unwrap();

    assert_eq!(page.sending.finish(task), Err(NotSent::NoRecipient));
    assert_eq!(page.asked(), []);
    let closed = "The pane picked has closed. Pick another.";
    assert_eq!(page.miss().as_deref(), Some(closed));
}

#[test]
fn a_pane_that_takes_no_paste_leaves_every_item_checked_and_the_next_send_clears_why() {
    let mut page = page();
    page.sending.session.lose_connection();

    page.press_send();
    page.host_answers(vec![log("boom")]);
    page.until_sent_or_missed();

    let no_paste = "Nothing was sent to Claude Code: its pane took no paste.";
    assert_eq!(page.miss().as_deref(), Some(no_paste));
    assert_eq!(page.offer(), to_send("2 to send"));
    assert_eq!(page.sending.notes(), Vec::<PathBuf>::new());
    page.press_send();
    assert_eq!(page.miss(), None);
}

#[test]
fn a_log_that_cannot_be_read_is_sent_as_why_beside_the_rest() {
    let mut page = page();
    page.press_send();

    page.host_answers(vec![CheckLog::Failed(ServiceReadFailure::NotRun)]);
    page.until_sent_or_missed();

    let note = page.note();
    assert!(note.contains("Its log could not be read: "), "{note}");
    assert!(note.contains("## src/a.rs:12"), "{note}");
}

#[test]
fn what_was_unticked_or_sent_outlives_a_read_of_the_same_items_and_one_that_failed() {
    let mut page = page();
    page.sending.click(REQUIRED_BOX);
    page.press_send();
    page.until_sent_or_missed();
    let is_kept = |page: &Page| {
        let spoken = page.spoken();
        spoken.labelled("Sent to Claude Code").len() == 1
            && spoken.labelled("Send test")[0].toggled == "False"
    };
    assert!(is_kept(&page));

    page.hear(checks(), vec![review_thread("src/a.rs")]);
    assert!(is_kept(&page));
    page.hear_answers(None, None);
    page.hear(checks(), vec![review_thread("src/a.rs")]);

    assert!(is_kept(&page));
}

#[test]
fn a_new_comment_head_or_pull_request_is_another_item_and_starts_as_one() {
    let mut page = page();
    page.sending.click(REQUIRED_BOX);
    page.sending.click(THREAD_BOX);
    assert_eq!(page.offer(), SendOffer::ToSend(None));

    let mut answered = review_thread("src/a.rs");
    answered.replies.push(thread_comment("c2", "Still wrong."));
    page.hear(checks(), vec![answered.clone()]);
    assert_eq!(page.toggled("Send src/a.rs:12"), "True");
    assert_eq!(page.toggled("Send test"), "False");

    page.shown.head_commit = "def5678".to_owned();
    page.hear_list();
    page.hear(checks(), vec![answered]);
    assert_eq!(page.toggled("Send test"), "True");

    page.sending.click(REQUIRED_BOX);
    page.shown.number = 8;
    page.hear_list();
    page.hear(checks(), Vec::new());
    assert_eq!(page.toggled("Send test"), "True");
}

#[test]
fn a_failed_thread_read_lets_an_old_heads_choices_go_and_keeps_the_threads() {
    let mut page = page();
    page.sending.click(REQUIRED_BOX);
    page.sending.click(THREAD_BOX);

    page.shown.head_commit = "def5678".to_owned();
    page.hear_list();
    page.hear_answers(Some(checks()), None);
    page.shown.head_commit = "abc1234".to_owned();
    page.hear_list();
    page.hear(checks(), vec![review_thread("src/a.rs")]);

    assert_eq!(page.toggled("Send test"), "True");
    assert_eq!(page.toggled("Send src/a.rs:12"), "False");
}

#[test]
fn choices_are_one_worktrees_own_and_go_with_it() {
    let page = page();
    let other = WorktreeId::new("/repos/feature");
    let thread = thread_item(&review_thread("src/a.rs"));
    page.sending.click(THREAD_BOX);
    let cx = page.sending.cx.clone();

    let state_in =
        |cx: &gpui::App, worktree: &WorktreeId| choices_of(worktree, cx).state_of(&thread);
    cx.update(|cx| {
        assert_eq!(state_in(cx, &worktree()), ItemState::Unchecked);
        assert_eq!(state_in(cx, &other), ItemState::Checked);

        forget_handoffs_but(|it| *it != worktree(), cx);
        assert_eq!(state_in(cx, &worktree()), ItemState::Checked);

        let gone = WorktreeId::new("/repos/gone");
        change_choices(&gone, cx, |it| it.toggle(&thread));
        assert_eq!(state_in(cx, &gone), ItemState::Checked);
    });
}

#[test]
fn a_page_with_nothing_to_send_or_a_merged_one_with_only_threads_has_no_foot() {
    let mut page = page();
    assert!(page.sending.is_drawn("send-foot-send"));
    let passed = || vec![check("build", CiRunStatus::Passed, true)];

    page.hear(passed(), Vec::new());
    assert_eq!(page.offer(), SendOffer::Nothing);
    assert!(!page.sending.is_drawn("send-foot-send"));

    page.hear(passed(), vec![review_thread("src/a.rs")]);
    assert_eq!(page.offer(), to_send("1 to send"));
    page.shown.state = PullRequestState::Merged;
    page.hear_list();
    assert_eq!(page.offer(), SendOffer::Nothing);
}
