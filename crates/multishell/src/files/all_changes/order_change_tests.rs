//! The tab's list and reads as what they are asked for changes under them.

use std::sync::Weak;

use gpui::{Entity, TestAppContext};
use multishell_core::model::review_comment::DiffSide;
use multishell_core::model::settings::{ChangeScope, DiffAlgorithm};
use multishell_daemon::ClientError;
use multishell_git::ChangesSince;
use tokio::sync::oneshot;

use super::super::review::test_support::{add_comment_on, comments, list_the_worktree};
use super::covered_window_tests::opened_in_all_changes;
use super::tests::{listed, listing_order, patched, path, reading_order, since_branch, tab_of};
use super::*;
use crate::workspace_state::change;

fn choose_algorithm(algorithm: DiffAlgorithm, cx: &mut TestAppContext) {
    cx.update(|cx| change(cx, |store| store.set_diff_algorithm(algorithm)));
}

/// The list under way, never to land, alive for as long as the tab waits on it.
fn hold_the_list_under_way(view: &Entity<AllChangesTab>, cx: &mut TestAppContext) -> Weak<()> {
    let held = Arc::new(());
    let is_waited_on = Arc::downgrade(&held);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            let under_way = view.listing.as_mut().unwrap();
            under_way._task = cx.spawn(async move |_, _| {
                let _held = held;
                std::future::pending::<()>().await;
            });
        });
    });
    is_waited_on
}

#[test]
fn an_algorithm_chosen_during_the_first_list_is_what_the_tab_comes_to_show() {
    let (mut opened, view) = opened_in_all_changes();
    let cx = &mut opened.scratch.cx;
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
        });
    });

    choose_algorithm(DiffAlgorithm::Patience, cx);

    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).listed_with.is_some()));
    opened.scratch.cx.read(|cx| {
        let view = view.read(cx);
        let read_with = view.read_with.as_ref().unwrap();
        assert_eq!(read_with.algorithm, DiffAlgorithm::Patience);
    });
}

#[test]
fn an_algorithm_chosen_after_the_first_list_failed_lists_again() {
    let (mut opened, view) = opened_in_all_changes();
    let cx = &mut opened.scratch.cx;
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
            view.listing = None;
            let (order, read_with) = (listing_order(ChangesSince::Head), reading_order());
            view.note_list_failed(&ClientError::Disconnected, order, read_with, cx);
        });
    });

    choose_algorithm(DiffAlgorithm::Patience, cx);

    assert!(cx.read(|cx| view.read(cx).listing.is_some()));
}

#[test]
fn a_list_already_asked_for_is_not_asked_again_by_a_change_it_does_not_depend_on() {
    let (mut opened, view) = opened_in_all_changes();
    let cx = &mut opened.scratch.cx;
    choose_algorithm(DiffAlgorithm::Patience, cx);
    let is_waited_on = hold_the_list_under_way(&view, cx);

    cx.update(|cx| {
        change(cx, |store| store.set_opens_terminal_on_create(true));
    });
    cx.run_until_parked();
    assert!(is_waited_on.upgrade().is_some());

    choose_algorithm(DiffAlgorithm::Histogram, cx);
    cx.run_until_parked();
    assert!(is_waited_on.upgrade().is_none());
}

#[test]
fn a_change_heard_during_a_list_leaves_that_list_to_land_and_owes_another() {
    let (mut opened, view) = opened_in_all_changes();
    let cx = &mut opened.scratch.cx;
    choose_algorithm(DiffAlgorithm::Patience, cx);
    let is_waited_on = hold_the_list_under_way(&view, cx);

    opened.save("saved during the list");
    opened.scratch.cx.run_until_parked();

    assert!(is_waited_on.upgrade().is_some());
    assert!(opened.scratch.cx.read(|cx| view.read(cx).is_list_owed));
}

#[gpui::test]
fn a_read_begun_under_the_last_scope_neither_shows_nor_moves_a_comment(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![Content::Unread], cx);
    let _folder = list_the_worktree(cx);
    let land_list = |since: ChangesSince, cx: &mut gpui::VisualTestContext| {
        let read_with = FileReadOrder {
            since: since.clone(),
            algorithm: DiffAlgorithm::default(),
        };
        view.update(cx, |view, cx| {
            view.land_list(listed(&[path(0)]), listing_order(since), read_with, cx);
        });
    };
    land_list(ChangesSince::Head, cx);
    let (answer, answered) = oneshot::channel::<()>();
    view.update(cx, |view, cx| {
        let reading = cx.spawn(async move |view, cx| {
            let _sent = answered.await;
            let _gone = view.update(cx, |view: &mut AllChangesTab, cx| {
                let content = patched(&[" x", " y", " quoted"]);
                view.land_read(&path(0), Some(content), false, cx);
            });
        });
        view.reads.insert(path(0), reading);
    });
    let (side, scope) = (DiffSide::Committed, ChangeScope::Branch);
    add_comment_on(&path(0), side, scope, 1, "quoted", cx);

    land_list(since_branch("refs/heads/main"), cx);
    let _dropped = answer.send(());
    cx.run_until_parked();

    let kept = &comments(cx)[0];
    assert_eq!(*kept.lines(), 1..=1);
    assert!(view.read_with(cx, |view, _| view.file_rows(0).is_none()));
}
