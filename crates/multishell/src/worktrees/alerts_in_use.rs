//! What a create and a removal over real git say when they fall short.

use super::removal::RemovalFailure;
use super::stages::{self, Stage, StageFailure, stage_of};
use super::{
    CreatedWorktree, CreationFailure, NewWorktree, create_worktree, refresh_project_on_request,
    stage_view,
};
use crate::agent_launch::hear_that_no_agent_is_installed;
use crate::alert_words::no_port_block;
use crate::scratch_project::{Scratch, git, scratch};
use crate::workspace::tests::show_window_in;
use crate::workspace::{alert, alerts_before_window_for_test};
use crate::workspace_state::{change, saved_workspace};

impl Scratch {
    /// As its asker has it, its setup maybe running on.
    fn create_in_hand(&mut self, order: NewWorktree) -> CreatedWorktree {
        let creating = self
            .cx
            .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));
        self.finish(creating).unwrap()
    }
}

#[test]
fn a_create_past_the_last_port_block_is_made_and_says_it_has_no_port() {
    let mut scratch = scratch();
    let last = multishell_core::model::port_block::HIGHEST_PORT;
    scratch
        .cx
        .update(|cx| change(cx, |store| store.set_port_block_start(last)));

    let created = scratch.create_in_hand(scratch.order("feat"));

    assert!(created.id.exists());
    assert_eq!(created.alert, Some(no_port_block("feat")));
    let shown = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(shown, []);
}

#[test]
fn a_create_with_a_port_block_says_nothing() {
    let mut scratch = scratch();
    let created = scratch.create_in_hand(scratch.order("feat"));
    assert_eq!(created.alert, None);
    let shown = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(shown, []);
}

/// A window, and a first tab set to start Claude Code, which is not installed.
fn scratch_starting_a_missing_agent() -> Scratch {
    let mut scratch = scratch();
    scratch.cx.update(|cx| {
        change(cx, |store| {
            store.set_opens_terminal_on_create(true);
            store.set_auto_starts_agent_on_create(true);
            store.set_preferred_agent(Some("claude"));
        });
    });
    show_window_in(&mut scratch.cx);
    scratch.cx.run_until_parked();
    scratch.cx.update(hear_that_no_agent_is_installed);
    scratch
}

const AGENT_NOT_INSTALLED: &str = "Claude Code is not installed";

#[test]
fn a_create_in_view_or_out_of_it_tells_only_its_asker_that_its_first_tabs_agent_is_missing() {
    for selects in [true, false] {
        let mut scratch = scratch_starting_a_missing_agent();
        let order = NewWorktree {
            selects,
            ..scratch.order("feat")
        };

        let created = scratch.create_in_hand(order);
        scratch.cx.run_until_parked();

        let title = created.alert.map(|words| words.title);
        assert_eq!(
            title.as_deref(),
            Some(AGENT_NOT_INSTALLED),
            "selects: {selects}"
        );
        assert!(!scratch.cx.has_pending_prompt(), "selects: {selects}");
        let tabs = scratch
            .cx
            .update(|cx| saved_workspace(cx).unwrap().tabs_in(&created.id).count());
        assert_eq!(tabs, 1, "selects: {selects}");
    }
}

#[test]
fn an_agent_found_missing_only_once_the_post_create_hook_ends_is_told_in_the_window() {
    let mut scratch = scratch_starting_a_missing_agent();
    scratch.set_own_hook("true");

    let created = scratch.create_in_hand(scratch.order("feat"));

    assert_eq!(created.alert, None);
    scratch.until(|cx| cx.has_pending_prompt());
}

#[test]
fn an_alert_a_click_raises_while_a_create_runs_goes_up_in_the_window_and_is_not_the_creates() {
    let mut scratch = scratch();
    show_window_in(&mut scratch.cx);
    let order = scratch.order("feat");
    let creating = scratch
        .cx
        .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));
    scratch.cx.update(|cx| alert(&no_port_block("clicked"), cx));

    let created = scratch.finish(creating).unwrap();

    assert_eq!(created.alert, None);
    assert!(scratch.cx.has_pending_prompt());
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
