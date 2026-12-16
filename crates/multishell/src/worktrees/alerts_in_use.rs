//! What a create and a removal over real git say when they fall short.

use super::removal::RemovalFailure;
use super::stages::{self, Stage, StageFailure, stage_of};
use super::{CreationFailure, create_worktree, refresh_project_on_request, stage_view};
use crate::alert_words::no_port_block;
use crate::scratch_project::{Scratch, git, scratch};
use crate::workspace::alerts_before_window_for_test;
use crate::workspace_state::change;

#[test]
fn a_create_past_the_last_port_block_is_made_and_says_it_has_no_port() {
    let mut scratch = scratch();
    let last = multishell_core::model::port_block::HIGHEST_PORT;
    scratch
        .cx
        .update(|cx| change(cx, |store| store.set_port_block_start(last)));

    let made = scratch.create("feat");

    assert!(made.exists());
    let alerts = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(alerts, [no_port_block("feat")]);
}

#[test]
fn a_create_with_a_port_block_says_nothing() {
    let mut scratch = scratch();
    scratch.create("feat");
    let alerts = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(alerts, []);
}

#[test]
fn a_create_where_a_removal_still_runs_says_so_and_one_where_a_removal_failed_does_not() {
    let mut scratch = scratch();
    let made = scratch.create("feat");
    let project = scratch.repository.clone();
    let refusal = |scratch: &mut Scratch| {
        let order = scratch.order("feat");
        let creating = scratch
            .cx
            .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));
        match scratch.finish(creating) {
            Err(CreationFailure::Refused { title, message }) => (title, message),
            other => panic!("{other:?}"),
        }
    };
    let removing = Stage::RemovingWorktree {
        moves_to_trash: true,
    };
    scratch
        .cx
        .update(|cx| stages::begin(&made, &project, "feat", removing, cx));

    let (title, message) = refusal(&mut scratch);

    assert_eq!(title, "A removal is still running there");
    let again = "is still being removed. Create it again once that removal has finished.";
    assert!(message.ends_with(again), "{message}");
    let failure = StageFailure::PreDeleteHook {
        did_finish: true,
        said: String::new(),
    };
    scratch.cx.update(|cx| stages::fail(&made, failure, cx));
    assert_eq!(refusal(&mut scratch).0, "Worktree not created");
}

#[test]
fn a_removal_refused_over_a_worktree_inside_says_so_on_the_pane_and_to_the_helper() {
    let mut scratch = scratch();
    let made = scratch.create("outer");
    let inner = made.join("inner");
    git(
        &scratch.repository,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "inner",
            inner.to_str().unwrap(),
        ],
    );
    let repository = scratch.repository.clone();
    let listing = scratch
        .cx
        .update(|cx| refresh_project_on_request(repository, cx));
    scratch.finish(listing);

    let refused = scratch.remove(&made);

    let Err(RemovalFailure::Refused { title, message }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(title, "Worktree not removed: it holds other work");
    assert!(message.contains(inner.to_str().unwrap()), "{message}");
    let stage = scratch
        .cx
        .update(|cx| stage_of(&made, cx).cloned())
        .unwrap();
    assert_eq!(stage_view::stage_wording(&stage).0, title);
    let Some(StageFailure::NotRemoved(words)) = stage.failure else {
        panic!("{stage:?}");
    };
    assert_eq!(words.message, message);
}
