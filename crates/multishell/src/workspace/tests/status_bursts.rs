use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use multishell_daemon::GitStateEvent;

use super::*;
use crate::git_state::{hear_events_for_test, status_of};
use crate::worktrees::{Stage, begin_stage_for_test, dismiss_stage_for_test};

const WORKTREES: usize = 150;

fn added_worktree(number: usize) -> WorktreeId {
    WorktreeId::new(format!("/repos/feature-{number}"))
}

fn status_of_added(number: usize) -> GitStateEvent {
    GitStateEvent::Status {
        worktree: added_worktree(number).to_path_buf(),
        status: status_with_insertions(number + 1),
    }
}

#[test]
fn the_statuses_of_150_worktrees_added_at_once_build_the_board_a_few_times() {
    let (_folder, mut store) = store_with_one_project();
    let added = (0..WORKTREES).map(|number| {
        let repository = ProjectId::new(REPOSITORY);
        Worktree::new(&added_worktree(number), repository, "a".to_owned())
    });
    let listed = listed(false).into_iter().chain(added).collect();
    store.replace_worktrees(listed, &ProjectId::new(REPOSITORY), &BTreeSet::new());
    let (mut cx, window) = window_over(store);
    let board = window
        .update(&mut cx, |workspace, _, _| workspace.board.clone())
        .unwrap();
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    cx.update(|cx| hear_events_for_test(events, cx));
    cx.run_until_parked();
    let builds = Rc::new(Cell::new(0));
    let counted = builds.clone();
    let _counting = cx.update(|cx| cx.observe(&board, move |_, _| counted.set(counted.get() + 1)));

    sender.send(status_of_added(0)).unwrap();
    cx.run_until_parked();
    let is_first_shown_at_once = cx.read(|cx| status_of(&added_worktree(0), cx).is_some());
    for number in 1..WORKTREES {
        sender.send(status_of_added(number)).unwrap();
        cx.executor().advance_clock(Duration::from_millis(5));
        cx.run_until_parked();
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    assert!(is_first_shown_at_once);
    let read = |cx: &App| {
        let read = |number: &usize| status_of(&added_worktree(*number), cx).is_some();
        (0..WORKTREES).filter(read).count()
    };
    assert_eq!(cx.read(read), WORKTREES);
    assert!(builds.get() <= 10, "{}", builds.get());
}

#[test]
fn another_event_after_a_status_is_taken_at_once_with_the_statuses_before_it() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    cx.update(|cx| hear_events_for_test(events, cx));
    let status = |worktree: &str| GitStateEvent::Status {
        worktree: worktree.into(),
        status: status_with_insertions(1),
    };
    let project = ProjectId::new(REPOSITORY);

    sender.send(status(REPOSITORY)).unwrap();
    cx.run_until_parked();
    sender.send(status(FEATURE)).unwrap();
    sender
        .send(GitStateEvent::Branches {
            project: project.to_path_buf(),
            default_branch: Some(crate::git_state::default_branch_for_test("origin/main")),
            detected_default_branch: None,
            last_commits: Default::default(),
            tips: Default::default(),
        })
        .unwrap();
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(FEATURE), cx).is_some());
        assert!(crate::git_state::default_branch_of(&project, cx).is_some());
    });
}

#[test]
fn a_status_of_a_worktree_that_goes_while_it_is_held_back_is_dropped() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    cx.update(|cx| hear_events_for_test(events, cx));
    for worktree in [REPOSITORY, FEATURE] {
        let status = status_with_insertions(1);
        let worktree = worktree.into();
        sender
            .send(GitStateEvent::Status { worktree, status })
            .unwrap();
    }
    cx.run_until_parked();

    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new())
        });
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(REPOSITORY), cx).is_some());
        assert!(status_of(&WorktreeId::new(FEATURE), cx).is_none());
    });
}

#[test]
fn a_status_read_amid_a_writing_is_dropped_though_the_writing_ends_while_it_is_held() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    cx.update(|cx| hear_events_for_test(events, cx));
    let feature = WorktreeId::new(FEATURE);
    cx.update(|cx| {
        begin_stage_for_test(
            &feature,
            &ProjectId::new(REPOSITORY),
            "f",
            Stage::PreDeleteHook,
            cx,
        );
    });
    for worktree in [REPOSITORY, FEATURE] {
        let status = status_with_insertions(1);
        let worktree = worktree.into();
        sender
            .send(GitStateEvent::Status { worktree, status })
            .unwrap();
    }
    cx.run_until_parked();

    cx.update(|cx| dismiss_stage_for_test(&feature, cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(status_of(&WorktreeId::new(REPOSITORY), cx).is_some());
        assert!(status_of(&feature, cx).is_none());
    });
}
