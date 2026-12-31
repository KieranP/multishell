mod send_foot;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Focusable, TestAppContext, VisualTestContext, WindowHandle};
use multishell_core::model::review_comment::{ReviewComment, ReviewCommentState};
use multishell_core::shared::id::PaneId;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::{SessionSummary, SessionUpdate};
use multishell_test_support::wait::poll_until;
use tempfile::TempDir;

use super::*;
use crate::drops_directory::DropsDirectory;
use crate::files_panel::PanelPage;
use crate::hosts::Hosts;
use crate::review_comments::{
    change_comments, comment_for_test, comments_in, set_comments_for_test,
};
use crate::terminal::daemon_session_for_test::DaemonSession;
use crate::test_support::scratch_project::{cut_link, host_not_connected, scratch_on_a_host};
use crate::workspace::tests::{
    has_keyboard, hear_summary_in, store_with_a_project_on, update_pane, window_over,
};

const REPOSITORY: &str = "/repos/demo";

pub(crate) struct Sending {
    pub(crate) folder: TempDir,
    pub(crate) repository: PathBuf,
    pub(crate) cx: TestAppContext,
    pub(crate) window: WindowHandle<Workspace>,
    pub(crate) pane: PaneId,
    pub(crate) session: DaemonSession,
}

fn comment_saying(text: &str) -> ReviewComment {
    comment_for_test("a.rs", 1, "one", text)
}

/// One comment waiting in a worktree whose pane runs `agent`.
pub(crate) fn one_comment_for(agent: &str) -> Sending {
    one_comment_on(None, agent)
}

/// As `one_comment_for`, the project on `host`.
pub(crate) fn one_comment_on(host: Option<&str>, agent: &str) -> Sending {
    let (folder, store) = store_with_a_project_on(host);
    one_comment_in(PathBuf::from(REPOSITORY), folder, store, agent)
}

/// As `one_comment_for`, in a worktree that `store` lists.
pub(crate) fn one_comment_in(
    repository: PathBuf,
    folder: TempDir,
    mut store: WorkspaceStore,
    agent: &str,
) -> Sending {
    let tab = store
        .open_tab(&WorktreeId::new(&repository), None, None)
        .unwrap();
    store.set_files_panel_mode(PanelPage::Review.mode());
    store.set_shows_files_panel(true);
    store.select_worktree(Some(&WorktreeId::new(&repository)));
    let (mut cx, window) = window_over(store);
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(DropsDirectory(folder.path().join("drops")));
        set_comments_for_test(folder.path().join("reviews"), cx);
        change_comments(&WorktreeId::new(&repository), cx, |it| {
            it.push(comment_saying("Guard it."))
        });
    });
    cx.run_until_parked();
    let session = DaemonSession::open();
    let pane = tab.focused_session_id;
    update_pane(window, pane, &mut cx, |pane, window, cx| {
        window.activate_window();
        session.show_in(pane, cx);
    });
    let mut sending = Sending {
        folder,
        repository,
        cx,
        window,
        pane,
        session,
    };
    sending.run_agent(Some(agent));
    sending
}

impl Sending {
    pub(crate) fn run_agent(&mut self, agent: Option<&str>) {
        let summary = SessionSummary {
            agent: agent.map(str::to_owned),
            ..SessionSummary::default()
        };
        hear_summary_in(self.window, self.pane, summary, &mut self.cx);
        self.cx.run_until_parked();
    }

    pub(crate) fn recipient(&mut self) -> HandoffRecipient {
        let pane = self.pane;
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let panes = workspace.panes().read(cx);
                let listed = handoff_recipients(&WorktreeId::new(&self.repository), panes, cx);
                let mut recipients = listed.into_iter().map(|it| it.recipient);
                recipients.find(|it| it.pane == pane)
            })
            .unwrap()
            .unwrap()
    }

    fn begin(&mut self, takes_keyboard: bool) -> Task<Result<usize, HandoffFailure>> {
        let recipient = self.recipient();
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.send_review(recipient, takes_keyboard, window, cx)
            })
            .unwrap()
    }

    pub(crate) fn finish<T: 'static>(&mut self, task: Task<T>) -> T {
        let (sent, received) = std::sync::mpsc::channel();
        let passing_on = self.cx.update(|cx| {
            cx.spawn(async move |_| {
                let _ended = sent.send(task.await);
            })
        });
        passing_on.detach();
        let mut answer = None;
        let cx = &mut self.cx;
        let is_answered = poll_until(Duration::from_secs(10), || {
            cx.run_until_parked();
            answer = received.try_recv().ok();
            answer.is_some()
        });
        assert!(is_answered);
        answer.unwrap()
    }

    fn send(&mut self) -> Result<usize, HandoffFailure> {
        let sending = self.begin(true);
        self.finish(sending)
    }

    pub(crate) fn states(&mut self) -> Vec<Option<String>> {
        self.cx.update(|cx| {
            let comments = comments_in(&WorktreeId::new(&self.repository), cx).iter();
            comments
                .map(|comment| match comment.state() {
                    ReviewCommentState::Sent { agent_name, .. } => Some(agent_name.clone()),
                    _ => None,
                })
                .collect()
        })
    }

    pub(crate) fn notes(&self) -> Vec<PathBuf> {
        files_in(&self.folder.path().join("drops"))
    }

    pub(crate) fn is_keyboard_in_pane(&mut self) -> bool {
        let mut visual = VisualTestContext::from_window(self.window.into(), &self.cx);
        visual.run_until_parked();
        has_keyboard(self.window, self.pane, &mut visual)
    }

    pub(crate) fn take_keyboard_from_pane(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let panel = workspace.files_panel().focus_handle(cx);
                window.focus(&panel, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }
}

pub(crate) fn files_in(drops: &Path) -> Vec<PathBuf> {
    let Ok(directories) = std::fs::read_dir(drops) else {
        return Vec::new();
    };
    directories
        .flat_map(|it| std::fs::read_dir(it.unwrap().path()).unwrap())
        .map(|file| file.unwrap().path())
        .collect()
}

#[test]
fn a_review_is_mentioned_at_the_agents_prompt_with_no_return_and_marked_sent() {
    let mut sending = one_comment_for("claude");
    sending.take_keyboard_from_pane();
    assert!(!sending.is_keyboard_in_pane());

    assert_eq!(sending.send(), Ok(1));

    let notes = sending.notes();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].ends_with("review-main.md"));
    let note = std::fs::read_to_string(&notes[0]).unwrap();
    assert!(note.contains("## a.rs:1\n\n    one\n\nGuard it.\n"));
    sending.session.type_text("typed next\r");
    let line_whole_where_no_return_came_first = "/review-main.md typed next";
    let echoed = sending
        .session
        .echoed_through(line_whole_where_no_return_came_first);
    assert!(echoed.contains("@/"), "{echoed:?}");
    assert_eq!(sending.states(), [Some("Claude Code".to_owned())]);
    assert!(sending.is_keyboard_in_pane());
}

#[test]
fn an_agent_that_reads_no_mentions_is_told_what_the_file_is() {
    let mut sending = one_comment_for("codex");

    assert_eq!(sending.send(), Ok(1));

    let echoed = sending.session.echoed_through(".md ");
    assert!(
        echoed.contains("Address the review comments in /"),
        "{echoed:?}"
    );
    assert!(!echoed.contains('@'), "{echoed:?}");
}

#[test]
fn a_send_that_takes_no_keyboard_leaves_it_where_it_was() {
    let mut sending = one_comment_for("claude");
    sending.take_keyboard_from_pane();

    let task = sending.begin(false);

    assert_eq!(sending.finish(task), Ok(1));
    assert!(!sending.is_keyboard_in_pane());
}

#[test]
fn a_pane_whose_connection_takes_no_paste_leaves_no_file_and_the_comments_wait() {
    let mut sending = one_comment_for("claude");
    sending.session.lose_connection();

    assert_eq!(sending.send(), Err(HandoffFailure::NotPasted));

    assert_eq!(sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(sending.states(), [None]);
}

#[test]
fn an_agent_that_leaves_while_the_file_is_written_is_pasted_nothing_and_leaves_no_file() {
    let mut sending = one_comment_for("codex");
    let task = sending.begin(true);
    sending.run_agent(None);

    assert_eq!(sending.finish(task), Err(HandoffFailure::NotPasted));
    assert_eq!(sending.notes(), Vec::<PathBuf>::new());
    assert_eq!(sending.states(), [None]);
}

#[test]
fn a_file_that_cannot_be_written_is_said_and_the_comments_wait() {
    let mut sending = one_comment_for("claude");
    std::fs::write(sending.folder.path().join("drops"), "").unwrap();

    let recipient = sending.recipient();
    sending
        .window
        .update(&mut sending.cx, |workspace, window, cx| {
            workspace.send_review_from_page(recipient, window, cx);
        })
        .unwrap();
    let is_said = poll_until(Duration::from_secs(10), || {
        sending.cx.run_until_parked();
        sending.cx.has_pending_prompt()
    });

    assert!(is_said);
    let (_, message) = sending.cx.pending_prompt().unwrap();
    assert!(
        message.starts_with("The file the agent would read could not be written: "),
        "{message}"
    );
    assert_eq!(sending.states(), [None]);
}

#[test]
fn a_second_send_before_the_first_lands_sends_nothing_and_a_later_one_the_rest() {
    let mut sending = one_comment_for("claude");
    let first = sending.begin(true);
    let second = sending.begin(true);

    assert_eq!(sending.finish(second), Ok(0));
    assert_eq!(sending.finish(first), Ok(1));
    assert_eq!(sending.notes().len(), 1);

    sending.cx.update(|cx| {
        let another = comment_saying("And this.");
        change_comments(&WorktreeId::new(REPOSITORY), cx, |it| it.push(another));
    });
    assert_eq!(sending.send(), Ok(1));
    assert_eq!(sending.notes().len(), 2);
}

#[test]
fn a_comment_edited_while_its_file_is_written_waits_with_its_new_text() {
    let mut sending = one_comment_for("claude");
    let task = sending.begin(true);
    sending.cx.update(|cx| {
        change_comments(&WorktreeId::new(REPOSITORY), cx, |it| {
            it[0].edit("Guard them all.".to_owned());
        });
    });

    assert_eq!(sending.finish(task), Ok(1));

    assert_eq!(sending.states(), [None]);
}

#[test]
fn a_note_for_an_agent_on_another_host_is_written_there_and_named_by_its_path_there() {
    let mut sending = one_comment_for("claude");
    let place = NotePlace::Host(sending.session.client.clone());
    let recipient = sending.recipient();
    let handoff = Handoff {
        file_name: "checks-main.md".to_owned(),
        document: "# One\n".to_owned(),
        sentence: str::to_owned,
    };

    let task = sending
        .window
        .update(&mut sending.cx, |workspace, window, cx| {
            workspace.hand_over_at(place, handoff, recipient, true, window, cx)
        })
        .unwrap();

    assert_eq!(sending.finish(task), Ok(()));
    assert_eq!(sending.notes(), Vec::<PathBuf>::new());
    let there = files_in(&sending.session.drops_directory());
    assert_eq!(there.len(), 1);
    assert_eq!(std::fs::read_to_string(&there[0]).unwrap(), "# One\n");
    let echoed = sending.session.echoed_through(".md ");
    assert!(echoed.contains("@/"), "{echoed:?}");
}

#[test]
fn a_note_to_a_host_that_is_away_says_it_cannot_be_reached_as_any_click_does() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = WorktreeId::new(&scratch.repository);
    scratch.cx.update(|cx| cut_link(&daemon, cx));
    scratch.until(|cx| cx.read(|cx| Hosts::of_worktree(&worktree, cx).is_none()));

    let writing = scratch.cx.update(|cx| {
        cx.spawn(async move |cx| {
            let (name, document) = ("conflicts.md".to_owned(), String::new());
            WrittenNote::write(&worktree, "claude", name, document, cx)
                .await
                .map(drop)
        })
    });

    assert_eq!(scratch.finish(writing), Err(host_not_connected()));
}
