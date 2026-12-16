//! What a create and a removal over real git say when they fall short.

use super::removal::RemovalFailure;
use super::shared_settings_in_use::{git, scratch};
use super::stages::{StageFailure, stage_of};
use super::{refresh_project_on_request, stage_view};
use crate::alert_words::no_port_block;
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
