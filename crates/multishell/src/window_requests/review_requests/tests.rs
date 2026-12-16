use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use gpui::{TestAppContext, WindowVisibility};
use multishell_core::model::settings::ChangeScope;
use multishell_daemon::control::control_id;

use super::*;
use crate::handoff::handoff_state::miss_on;
use crate::handoff::tests::{Sending, one_comment_for};
use crate::review_comments::set_comments_for_test;
use crate::scratch_project::{Scratch, git, scratch};
use crate::window_requests::MainWindow;
use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
use crate::workspace_state::change;

const REPOSITORY: &str = "/repos/demo";

fn order(side: DiffSide, lines: [i64; 2], text: &str) -> ReviewCommentOrder {
    ReviewCommentOrder {
        worktree_id: None,
        path: "a.rs".to_owned(),
        side,
        lines,
        text: text.to_owned(),
    }
}

fn comment(path: &str, side: DiffSide, line: u32) -> ReviewComment {
    ReviewComment::new(
        path.to_owned(),
        side,
        ChangeScope::Modified,
        line..=line + 1,
        vec!["one".to_owned(), "two".to_owned()],
        "Guard it.".to_owned(),
    )
}

/// `a.rs` with its second line changed, in a tab in front.
struct Adding {
    scratch: Scratch,
    file: PathBuf,
}

fn file_tab_in_front() -> Adding {
    let mut scratch = scratch();
    let repository = scratch.repository.clone();
    let file = repository.join("a.rs");
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    git(&repository, &["add", "a.rs"]);
    git(&repository, &["commit", "-q", "-m", "a"]);
    std::fs::write(&file, "one\n2\nthree\n").unwrap();
    let reviews = scratch.root.join("reviews");
    scratch.cx.update(|cx| {
        set_comments_for_test(reviews, cx);
        change(cx, |store| {
            store.open_file_tab("a.rs", &repository);
            store.select_worktree(Some(&repository));
        });
    });
    let window = show_window_in(&mut scratch.cx);
    scratch.cx.update(|cx| cx.set_global(MainWindow(window)));
    scratch.cx.run_until_parked();
    Adding { scratch, file }
}

impl Adding {
    fn add(&mut self, order: ReviewCommentOrder) -> Result<WorktreeId, ControlRefusal> {
        let adding = self
            .scratch
            .cx
            .update(|cx| cx.spawn(async move |cx| add(&order, cx).await));
        self.scratch.finish(adding)
    }

    fn comments(&mut self) -> Vec<(String, Vec<String>, String)> {
        let repository = self.scratch.repository.clone();
        self.scratch.cx.update(|cx| {
            let comments = comments_in(&repository, cx).iter();
            comments
                .map(|it| (it.path.clone(), it.quote.clone(), it.text().to_owned()))
                .collect()
        })
    }

    fn tab(&mut self) -> Uuid {
        self.scratch
            .cx
            .update(|cx| saved_workspace(cx).unwrap().file_tabs[0].id.uuid())
    }
}

fn quoted(lines: &[&str], text: &str) -> (String, Vec<String>, String) {
    let quote = lines.iter().map(|&line| line.to_owned()).collect();
    ("a.rs".to_owned(), quote, text.to_owned())
}

#[test]
fn the_list_is_in_the_order_send_writes_and_names_an_agent_only_once_sent() {
    let mut sent = comment("b.rs", DiffSide::OnDisk, 3);
    sent.mark_sent("Codex", SystemTime::UNIX_EPOCH);
    let on_disk = comment("a.rs", DiffSide::OnDisk, 7);
    let removed = comment("a.rs", DiffSide::Committed, 7);
    let id = |comment: &ReviewComment| comment.id.uuid().to_string().to_uppercase();
    let listed = |comment: &ReviewComment, is_on_removed_lines: bool| {
        json!({
            "id": id(comment),
            "path": "a.rs",
            "isOnRemovedLines": is_on_removed_lines,
            "firstLine": 7,
            "lastLine": 8,
            "state": "pending",
            "hasChangedLines": false,
            "text": "Guard it.",
        })
    };

    assert_eq!(
        listing("w-1", &[sent.clone(), on_disk.clone(), removed.clone()]),
        json!({
            "worktree": "w-1",
            "comments": [
                listed(&removed, true),
                listed(&on_disk, false),
                {
                    "id": id(&sent),
                    "path": "b.rs",
                    "isOnRemovedLines": false,
                    "firstLine": 3,
                    "lastLine": 4,
                    "state": "sent",
                    "agent": "Codex",
                    "hasChangedLines": false,
                    "text": "Guard it.",
                },
            ],
        })
    );
}

#[test]
fn an_added_comment_quotes_the_file_as_it_now_is_and_trims_its_text() {
    let mut adding = file_tab_in_front();
    std::fs::write(&adding.file, "one\n2 again\nthree\n").unwrap();

    let added = adding.add(order(DiffSide::OnDisk, [2, 3], "  Why?\n"));

    assert_eq!(added, Ok(adding.scratch.repository.clone()));
    assert_eq!(adding.comments(), [quoted(&["2 again", "three"], "Why?")]);
    assert_eq!(
        adding.add(order(DiffSide::Committed, [2, 2], "Keep it.")),
        Ok(adding.scratch.repository.clone())
    );
    assert_eq!(adding.comments()[1], quoted(&["two"], "Keep it."));
}

#[test]
fn a_comment_on_a_link_goes_on_the_file_it_links_to() {
    let mut adding = file_tab_in_front();
    std::os::unix::fs::symlink("a.rs", adding.scratch.repository.join("link.rs")).unwrap();
    let on_the_link = ReviewCommentOrder {
        path: "link.rs".to_owned(),
        ..order(DiffSide::OnDisk, [1, 1], "Why?")
    };

    assert!(adding.add(on_the_link).is_ok());

    assert_eq!(adding.comments(), [quoted(&["one"], "Why?")]);
}

#[test]
fn a_comment_is_refused_while_the_window_showing_its_tab_is_covered() {
    let mut adding = file_tab_in_front();
    let window = adding.scratch.cx.update(|cx| main_window(cx).unwrap());
    let show = |adding: &mut Adding, visibility| {
        let cx = &adding.scratch.cx;
        cx.simulate_window_visibility_change(window.into(), visibility);
        cx.run_until_parked();
    };

    show(&mut adding, WindowVisibility::Hidden);
    let refused = adding.add(order(DiffSide::OnDisk, [1, 1], "Why?"));
    show(&mut adding, WindowVisibility::Visible);
    let added = adding.add(order(DiffSide::OnDisk, [1, 1], "Why?"));

    assert_eq!(refused, Err(ControlRefusal::WindowCovered {}));
    assert_eq!(added, Ok(adding.scratch.repository.clone()));
    assert_eq!(adding.comments().len(), 1);
}

#[test]
fn lines_the_tab_lacks_or_that_hold_nothing_removed_are_refused_and_add_nothing() {
    let mut adding = file_tab_in_front();
    let path = || "a.rs".to_owned();

    assert_eq!(
        adding.add(order(DiffSide::OnDisk, [3, 9], "Why?")),
        Err(ControlRefusal::NoReviewLines { path: path() })
    );
    assert_eq!(
        adding.add(order(DiffSide::Committed, [1, 1], "Why?")),
        Err(ControlRefusal::NoRemovedLines { path: path() })
    );
    assert_eq!(adding.comments(), []);
}

#[test]
fn a_file_that_now_reads_as_binary_is_refused_as_a_notice() {
    let mut adding = file_tab_in_front();
    std::fs::write(&adding.file, b"one\0two\n").unwrap();

    let refused = adding.add(order(DiffSide::OnDisk, [1, 1], "Why?"));

    let id = adding.tab();
    assert_eq!(refused, Err(ControlRefusal::FileTabShowsNotice { id }));
}

#[test]
fn a_fresh_read_answers_though_its_tab_is_hidden_first_and_a_hidden_tab_is_refused() {
    let mut adding = file_tab_in_front();
    let (id, repository) = (adding.tab(), adding.scratch.repository.clone());
    let reading = adding.scratch.cx.update(|cx| {
        let view = shown_file_tab(id, cx).unwrap();
        let reading = view.update(cx, FileTab::read_afresh);
        change(cx, |store| store.open_file_tab("other.rs", &repository));
        view.update(cx, |view, cx| view.set_in_front(false, cx));
        cx.spawn(async move |_| reading.await)
    });

    assert!(adding.scratch.finish(reading).is_err());
    assert_eq!(
        adding.add(order(DiffSide::OnDisk, [1, 1], "Why?")),
        Err(ControlRefusal::TabNotShown { id })
    );
    assert_eq!(adding.comments(), []);
}

#[test]
fn blank_text_is_refused_before_the_tab_is_looked_for_and_then_a_file_in_no_tab() {
    let (_folder, mut store) = store_with_one_project();
    store.set_opens_terminal_on_select(false);
    store.select_worktree(Some(&PathBuf::from(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| cx.set_global(MainWindow(window)));
    let mut refused = |text: &str| {
        let order = order(DiffSide::OnDisk, [1, 1], text);
        let adding = cx.update(|cx| cx.spawn(async move |cx| add(&order, cx).await));
        answer_of(adding, &mut cx).unwrap_err()
    };

    assert_eq!(
        refused(" \n "),
        ControlRefusal::InvalidValue {
            key: "text".to_owned(),
            value: " \n ".to_owned()
        }
    );
    assert_eq!(
        refused("Why?"),
        ControlRefusal::NoReviewTab {
            path: "a.rs".to_owned()
        }
    );
}

fn answer_of<T: 'static>(task: gpui::Task<T>, cx: &mut TestAppContext) -> T {
    let (sent, received) = std::sync::mpsc::channel();
    cx.update(|cx| {
        cx.spawn(async move |_| {
            let _ended = sent.send(task.await);
        })
        .detach();
    });
    cx.run_until_parked();
    received.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn a_line_naming_no_worktree_acts_on_the_one_in_view_and_is_refused_where_there_is_none() {
    let sending = one_comment_for("claude");
    sending.cx.update(|cx| {
        let id = control_id::worktree(REPOSITORY);
        let listed = list_comments(None, cx);
        assert!(listed.output.is_some());
        assert_eq!(listed, list_comments(Some(&id), cx));
        let unknown = ControlRefusal::NoWorktree {
            id: "w-00000000".to_owned(),
        };
        assert_eq!(list_comments(Some("w-00000000"), cx).refusal, Some(unknown));

        change(cx, |store| store.select_worktree(None));
        let refused = clear_comments(None, false, cx).refusal;
        assert_eq!(refused, Some(ControlRefusal::NothingInView {}));
        assert_eq!(pending_count(&REPOSITORY.into(), cx), 1);
    });
}

#[test]
fn clear_with_sent_leaves_the_pending_and_without_it_leaves_nothing() {
    let sending = one_comment_for("claude");
    let worktree = WorktreeId::from(REPOSITORY);
    sending.cx.update(|cx| {
        change_comments(&worktree, cx, |comments| {
            let mut sent = comment("b.rs", DiffSide::OnDisk, 1);
            sent.mark_sent("Codex", SystemTime::UNIX_EPOCH);
            comments.push(sent);
        });

        assert!(clear_comments(None, true, cx).output.is_some());
        let left: Vec<&str> = comments_in(&worktree, cx)
            .iter()
            .map(|it| it.path.as_str())
            .collect();
        assert_eq!(left, ["a.rs"]);

        assert!(clear_comments(None, false, cx).output.is_some());
        assert_eq!(comments_in(&worktree, cx), []);
    });
}

fn send_to(sending: &mut Sending, to: Option<Uuid>) -> Result<WorktreeId, ControlRefusal> {
    let window = sending.window;
    let task = sending.cx.update(|cx| {
        cx.set_global(MainWindow(window));
        cx.spawn(async move |cx| send(None, to, cx).await)
    });
    sending.finish(task)
}

fn said_over_foot(sending: &mut Sending) -> Option<String> {
    sending
        .cx
        .update(|cx| miss_on(PanelPage::Review, &REPOSITORY.into(), cx).map(str::to_owned))
}

#[test]
fn a_send_marks_the_comments_sent_to_the_agent_and_leaves_the_keyboard_where_it_was() {
    for is_named in [true, false] {
        let mut sending = one_comment_for("claude");
        sending.take_keyboard_from_pane();
        let named = is_named.then(|| sending.pane.uuid());

        assert_eq!(send_to(&mut sending, named), Ok(REPOSITORY.into()));

        assert_eq!(sending.states(), [Some("Claude Code".to_owned())]);
        assert!(!sending.is_keyboard_in_pane());
        assert_eq!(
            send_to(&mut sending, named),
            Err(ControlRefusal::NothingToSend {
                id: control_id::worktree(REPOSITORY)
            })
        );
    }
}

#[test]
fn a_send_to_a_pane_that_has_closed_says_so_over_the_foot_and_one_with_no_agent_does_not() {
    let mut sending = one_comment_for("claude");
    let refused = Err(ControlRefusal::NoRecipient {
        id: control_id::worktree(REPOSITORY),
    });
    let pane = sending.pane.uuid();
    sending.run_agent(None);

    assert_eq!(send_to(&mut sending, Some(pane)), refused);
    assert_eq!(send_to(&mut sending, None), refused);
    assert_eq!(said_over_foot(&mut sending), None);

    assert_eq!(send_to(&mut sending, Some(Uuid::new_v4())), refused);
    assert_eq!(
        said_over_foot(&mut sending).as_deref(),
        Some("The pane picked has closed. Pick another.")
    );
    assert_eq!(sending.states(), [None]);
}

#[test]
fn a_file_that_cannot_be_written_is_answered_by_its_alert_which_no_window_shows() {
    let mut sending = one_comment_for("claude");
    std::fs::write(sending.folder.path().join("drops"), "").unwrap();

    let refused = send_to(&mut sending, None);

    let Err(ControlRefusal::Alert { message, .. }) = refused else {
        panic!("{refused:?}");
    };
    assert!(message.starts_with("The file the agent would read could not be written: "));
    sending.cx.run_until_parked();
    assert!(!sending.cx.has_pending_prompt());
    assert_eq!(said_over_foot(&mut sending), None);
    assert_eq!(sending.states(), [None]);
}
