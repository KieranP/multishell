use multishell_core::model::project::ProjectId;
use std::future::pending;

use multishell_git::BranchUpstream;
use multishell_services::{
    BranchServices, CiFailureExcerpt, CiFailureReport, CiPageReading, CiRun, CiRunDetails,
    CiRunStatus, LastRead, ServiceReadFailure,
};
use multishell_ui::nodes_for_test::SpokenNodes;

use super::*;
use crate::handoff::handoff_state::miss_on;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::tests::{Sending, one_comment_for};
use crate::services::samples::{ci_job, ci_run, ci_run_details};
use crate::services::{ci_failures_offer, hear_branch_for_test, hear_ci_page};
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";
pub(crate) const LIST_BOX: &str = "ci-latest-run-box 0";
const LINT_BOX: &str = "ci-job-box 1";
const OUTPUT_BOX: &str = "ci-run-output-box 0";
const REPORT: [(Option<&str>, &str); 2] = [(Some("lint"), "unused import"), (None, "bad config")];

pub(crate) struct Page {
    pub(crate) sending: Sending,
    shown: CiRun,
    local_tip: String,
}

/// The page of a run that ended with `build` passed and `lint` and `test`
/// failed, its worktree's pane running Claude Code.
pub(crate) fn page() -> Page {
    page_over(one_comment_for("claude"))
}

pub(crate) fn page_over(sending: Sending) -> Page {
    let mut page = Page {
        sending,
        shown: CiRun {
            is_finished: true,
            ..ci_run("abc1234", CiRunStatus::Failed)
        },
        local_tip: "abc1234def".to_owned(),
    };
    page.sending.cx.update(|cx| {
        change(cx, |store| store.set_files_panel_mode(PAGE.mode()));
    });
    page.hear_run();
    page.hear(Some(&REPORT));
    page
}

fn worktree() -> WorktreeId {
    WorktreeId::new(REPOSITORY)
}

pub(crate) fn to_send(words: &str) -> SendOffer {
    SendOffer::ToSend(Some(words.to_owned()))
}

impl Page {
    fn hear_run(&mut self) {
        let services = BranchServices {
            upstream: Some(BranchUpstream {
                remote: "origin".to_owned(),
                branch: "feat".to_owned(),
                tip: None,
            }),
            ci_run: Some(self.shown.clone()),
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

    fn hear(&mut self, report: Option<&[(Option<&str>, &str)]>) {
        let excerpt = |(job, text): &(Option<&str>, &str)| CiFailureExcerpt {
            workflow: None,
            job: job.map(str::to_owned),
            text: (*text).to_owned(),
            cut_lines: 0,
        };
        let jobs = [
            ("build", CiRunStatus::Passed),
            ("lint", CiRunStatus::Failed),
            ("test", CiRunStatus::Failed),
        ];
        self.hear_details(CiRunDetails {
            run: self.shown.id.clone(),
            report: LastRead {
                answer: report.map(|excerpts| CiFailureReport {
                    excerpts: excerpts.iter().map(excerpt).collect(),
                    is_cut_short: false,
                }),
                failure: None,
            },
            ..ci_run_details(jobs.map(|(name, status)| ci_job(name, status)).into())
        });
    }

    pub(crate) fn hear_details(&mut self, details: CiRunDetails) {
        let reading = CiPageReading {
            details: vec![details],
            ..CiPageReading::default()
        };
        self.sending.cx.update(|cx| {
            hear_ci_page(worktree(), reading, cx);
            cx.refresh_windows();
        });
        self.sending.cx.run_until_parked();
    }

    pub(crate) fn offer(&self) -> SendOffer {
        self.sending
            .cx
            .read(|cx| ci_failures_offer(&worktree(), cx))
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

    fn begin(&mut self) -> Task<Result<Sent, NotSent>> {
        let recipient = self.sending.recipient();
        self.sending
            .window
            .update(&mut self.sending.cx, |workspace, window, cx| {
                let target = SendTarget::Drawn(recipient);
                workspace.send_ci_failures(worktree(), target, true, pending(), window, cx)
            })
            .unwrap()
    }

    fn press_send(&mut self) {
        self.sending.click("send-foot-send");
        self.sending.until(|it| {
            it.cx
                .read(|cx| !matches!(ci_failures_offer(&worktree(), cx), SendOffer::Reading(_)))
        });
    }

    pub(crate) fn notes(&self) -> Vec<String> {
        let notes = self.sending.notes();
        assert!(notes.iter().all(|it| it.ends_with("ci-feat.md")));
        let text = |note| std::fs::read_to_string(note).unwrap();
        notes.iter().map(text).collect()
    }
}

#[test]
fn every_failed_job_and_run_output_start_checked_and_a_passed_job_has_no_box() {
    let page = page();

    assert_eq!(page.offer(), to_send("3 to send"));
    for label in [
        "Send lint",
        "Send test",
        "Send Run output",
        "Send all failures",
    ] {
        assert_eq!(page.toggled(label), "True", "{label}");
    }
    assert!(page.spoken().labelled("Send build").is_empty());
    assert_eq!(page.spoken().labelled("Send, 3 to send").len(), 1);
}

#[test]
fn a_click_on_a_box_changes_it_alone_and_the_lists_box_changes_them_all() {
    let page = page();

    page.sending.click(LINT_BOX);
    assert_eq!(page.toggled("Send lint"), "False");
    assert_eq!(page.toggled("Send all failures"), "Mixed");
    assert_eq!(
        page.sending.cx.read(crate::services::asked_pages_for_test),
        []
    );

    page.sending.click(LIST_BOX);
    assert_eq!(page.offer(), to_send("3 to send"));
    page.sending.click(LIST_BOX);
    assert_eq!(page.offer(), SendOffer::ToSend(None));
    assert!(page.sending.is_drawn("ci-workflow r1 0"));
}

#[test]
fn a_collapsed_run_says_how_many_it_would_send_until_none_is_checked() {
    let page = page();
    let title = |page: &Page, title: &str| page.spoken().labelled(title).len();
    assert_eq!(title(&page, "Latest run"), 1);

    page.sending.click("ci-latest-run");
    assert_eq!(title(&page, "Latest run, 3 to send"), 1);
    assert_eq!(page.toggled("Send all failures"), "True");

    page.sending.click(LIST_BOX);
    assert_eq!(title(&page, "Latest run"), 1);
}

#[test]
fn the_job_rows_end_in_one_column_whether_each_can_be_sent_or_not() {
    let page = page();
    let mut visual = page.sending.visual();

    let passed = visual.debug_bounds("ci-job r1 0 0").unwrap();
    let failed = visual.debug_bounds("ci-job r1 0 1").unwrap();
    let lint = visual.debug_bounds(LINT_BOX).unwrap();
    let output = visual.debug_bounds(OUTPUT_BOX).unwrap();

    assert_eq!(passed.right(), failed.right());
    assert!(lint.left() >= failed.right());
    assert_eq!(lint.right(), output.right());
}

#[test]
fn send_writes_the_checked_failures_and_marks_each_sent_until_its_mark_is_clicked() {
    let mut page = page();
    page.sending.click(OUTPUT_BOX);

    page.press_send();

    let notes = page.notes();
    assert_eq!(notes.len(), 1);
    let note = &notes[0];
    assert!(
        note.contains("## ci / lint\n\n    unused import\n"),
        "{note}"
    );
    assert!(note.contains("## ci / test"), "{note}");
    assert!(!note.contains("bad config"), "{note}");
    assert!(!note.contains("not the worktree's"), "{note}");
    assert!(page.sending.session.echoed_through(".md ").contains("@/"));
    let summary = "2 jobs sent to Claude Code";
    assert_eq!(page.offer(), SendOffer::Sent(summary.to_owned()));
    assert_eq!(page.spoken().labelled("Sent to Claude Code").len(), 2);
    assert_eq!(page.toggled("Send all failures"), "False");

    page.sending.click(LINT_BOX);
    assert_eq!(page.offer(), to_send("1 to send"));
    assert_eq!(page.toggled("Send lint"), "True");
}

#[test]
fn a_send_with_run_output_in_it_counts_failures_and_leaves_no_box_over_the_list() {
    let mut page = page();

    page.press_send();

    let summary = "3 failures sent to Claude Code";
    assert_eq!(page.offer(), SendOffer::Sent(summary.to_owned()));
    assert!(!page.sending.is_drawn(LIST_BOX));
    assert_eq!(page.spoken().labelled("Sent to Claude Code").len(), 3);
}

#[test]
fn a_run_of_another_commit_than_the_worktrees_is_said_to_be() {
    let mut page = page();
    page.local_tip = "fff0000".to_owned();
    page.hear_run();

    page.press_send();

    let warning = "This ran on abc1234, not the worktree's current commit.";
    assert_eq!(page.notes()[0].matches(warning).count(), 3);
}

#[test]
fn a_second_send_before_the_first_lands_sends_nothing_twice() {
    let mut page = page();
    let first = page.begin();
    let reading = SendOffer::Reading("Reading what to send".to_owned());
    assert_eq!(page.offer(), reading);
    let second = page.begin();

    assert_eq!(page.sending.finish(second), Err(NotSent::AlreadySending));
    assert_eq!(page.sending.finish(first).unwrap().item_count, 3);
    assert_eq!(page.notes().len(), 1);
}

#[test]
fn a_send_under_way_on_the_pull_request_page_leaves_this_pages_on() {
    let mut page = page();
    let claim = page.sending.cx.update(|cx| {
        let claim = claim_send(PanelPage::PullRequest, &worktree(), cx);
        claim.unwrap()
    });

    assert_eq!(page.offer(), to_send("3 to send"));
    page.press_send();

    assert_eq!(page.notes().len(), 1);
    page.sending.cx.update(|cx| claim.end(cx));
}

#[test]
fn a_pane_that_takes_no_paste_leaves_every_item_checked_and_the_foot_says_so() {
    let mut page = page();
    page.sending.session.lose_connection();

    page.press_send();

    let no_paste = "Nothing was sent to Claude Code: its pane took no paste.";
    assert_eq!(page.miss().as_deref(), Some(no_paste));
    assert!(page.sending.is_drawn("send-foot-miss"));
    assert_eq!(page.offer(), to_send("3 to send"));
    assert!(page.notes().is_empty());
}

#[test]
fn a_job_sent_while_its_run_goes_says_so_and_comes_back_checked_with_its_report() {
    let mut page = page();
    page.shown.is_finished = false;
    page.hear_run();
    page.hear(None);
    let note_to_come = "ci-job-note r1 0 1";
    assert!(page.sending.is_drawn(note_to_come));
    assert!(!page.sending.is_drawn("ci-job-note r1 0 0"));

    page.press_send();
    let unread = "Its report was not read yet: the run was still going.";
    assert_eq!(page.notes()[0].matches(unread).count(), 2);
    assert_eq!(page.spoken().labelled("Sent to Claude Code").len(), 2);

    page.shown.is_finished = true;
    page.hear_run();
    page.hear(Some(&REPORT));
    assert!(!page.sending.is_drawn(note_to_come));
    assert_eq!(page.offer(), to_send("3 to send"));
}

#[test]
fn what_was_unticked_or_sent_outlives_a_read_of_the_same_run_and_one_that_failed() {
    let mut page = page();
    page.sending.click(LINT_BOX);
    page.press_send();
    let is_kept = |page: &Page| {
        page.toggled("Send lint") == "False"
            && page.spoken().labelled("Sent to Claude Code").len() == 2
    };
    assert!(is_kept(&page));

    page.hear(Some(&REPORT));
    assert!(is_kept(&page));
    page.hear(None);
    page.hear_details(CiRunDetails {
        workflows: Err(ServiceReadFailure::TimedOut).into(),
        ..ci_run_details(Vec::new())
    });
    assert_eq!(page.offer(), SendOffer::Nothing);
    page.hear(Some(&REPORT));

    assert!(is_kept(&page));
}

#[test]
fn a_newer_run_starts_checked_and_lets_go_of_the_one_before() {
    let mut page = page();
    page.sending.click(LINT_BOX);

    page.shown.id = "r2".to_owned();
    page.hear_run();
    page.hear(Some(&REPORT));
    assert_eq!(page.offer(), to_send("3 to send"));
    assert_eq!(page.toggled("Send lint"), "True");

    page.shown.id = "r1".to_owned();
    page.hear_run();
    page.hear(Some(&REPORT));
    assert_eq!(page.toggled("Send lint"), "True");
}

#[test]
fn a_newer_run_with_nothing_to_send_drops_the_foot_and_what_the_last_send_said() {
    let mut page = page();
    page.press_send();
    assert!(matches!(page.offer(), SendOffer::Sent(_)));

    page.shown = CiRun {
        id: "r2".to_owned(),
        ..ci_run("abc1234", CiRunStatus::Passed)
    };
    page.hear_run();

    assert_eq!(page.offer(), SendOffer::Nothing);
    assert!(!page.sending.is_drawn("send-foot-send"));
    assert!(!page.sending.is_drawn(LIST_BOX));
}
