//! What a create and a removal over real git say when they fall short.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use std::path::PathBuf;

use super::removal::RemovalFailure;
use super::stages::{self, Stage, StageFailure, stage_of};
use super::{
    CreatedWorktree, CreationFailure, NewWorktree, ask_to_remove, create_worktree,
    refresh_project_on_request,
};
use crate::agent_launch::hear_that_no_agent_is_installed;
use crate::alert_words::{AlertWords, no_port_block};
use crate::alerts::{alert, alerts_before_window_for_test};
use crate::projects;
use crate::scratch_project::{
    Scratch, cut_link, git, host_not_connected, scratch, scratch_on_a_host, stall_link,
};
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, saved_workspace};

impl Scratch {
    /// As its asker has it, its setup maybe running on.
    pub(super) fn create_in_hand(&mut self, order: NewWorktree) -> CreatedWorktree {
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
    assert_eq!(created.missing_port, Some(no_port_block("feat")));
    assert_eq!(created.alert, None);
    let shown = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(shown, []);
}

#[test]
fn a_create_with_a_port_block_says_nothing() {
    let mut scratch = scratch();
    let created = scratch.create_in_hand(scratch.order("feat"));
    assert_eq!((created.alert, created.missing_port), (None, None));
    let shown = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(shown, []);
}

#[test]
fn a_create_whose_agent_is_missing_says_that_alone_though_it_has_no_port_either() {
    let mut scratch = scratch_starting_a_missing_agent();
    let last = multishell_core::model::port_block::HIGHEST_PORT;
    scratch
        .cx
        .update(|cx| change(cx, |store| store.set_port_block_start(last)));

    let created = scratch.create_in_hand(scratch.order("feat"));

    let title = created.alert.map(|words| words.title);
    assert_eq!(title.as_deref(), Some(AGENT_NOT_INSTALLED));
    assert_eq!(created.missing_port, None);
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
    let made = WorktreeId::new(scratch.create("feat"));
    let project = ProjectId::new(&scratch.repository);
    let refusal = |scratch: &mut Scratch| {
        let order = scratch.order("feat");
        let creating = scratch
            .cx
            .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));
        match scratch.finish(creating) {
            Err(CreationFailure::Refused(words)) => words,
            other => panic!("{other:?}"),
        }
    };
    let removing = Stage::RemovingWorktree {
        moves_to_trash: true,
    };
    scratch
        .cx
        .update(|cx| stages::begin(&made, &project, "feat", removing, cx));

    let AlertWords { title, message } = refusal(&mut scratch);

    assert_eq!(title, "A removal is still running there");
    let again = "is still being removed. Create it again once that removal has finished.";
    assert!(message.ends_with(again), "{message}");
    let failure = StageFailure::PreDeleteHook {
        did_finish: true,
        said: String::new(),
    };
    scratch.cx.update(|cx| stages::fail(&made, failure, cx));
    assert_eq!(refusal(&mut scratch).title, "Worktree not created");
}

#[test]
fn a_refresh_of_a_project_whose_host_is_away_says_so_and_leaves_it_dimmed() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let repository = ProjectId::new(&scratch.repository);
    let refreshing = scratch.cx.update(|cx| {
        cut_link(&daemon, cx);
        projects::mark_unreadable(&repository, cx);
        refresh_project_on_request(repository.clone(), cx)
    });
    scratch.finish(refreshing);

    let (alerts, is_dimmed) = scratch.cx.update(|cx| {
        let is_dimmed = projects::is_missing(&repository, cx);
        (alerts_before_window_for_test(cx), is_dimmed)
    });

    assert_eq!(alerts, [host_not_connected()]);
    assert!(is_dimmed);
}

#[test]
fn a_refresh_whose_host_drops_says_nothing_of_a_project_removed_meanwhile() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let repository = ProjectId::new(&scratch.repository);

    let refreshing = scratch.cx.update(|cx| {
        stall_link(&daemon, cx);
        refresh_project_on_request(repository.clone(), cx)
    });
    scratch.cx.run_until_parked();
    scratch.cx.update(|cx| {
        change(cx, |store| store.remove_project(&repository));
        cut_link(&daemon, cx);
    });
    scratch.finish(refreshing);

    let alerts = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(alerts, []);
}

const HOLDS_OTHER_WORK: &str = "Worktree not removed: it holds other work";

/// `outer` with the worktree `outer/inner` in it, over which its removal is refused.
fn worktree_holding_another(scratch: &mut Scratch) -> (PathBuf, String) {
    let outer = scratch.create("outer");
    let inner = outer.join("inner").to_str().unwrap().to_owned();
    git(
        &scratch.repository,
        &["worktree", "add", "-q", "-b", "inner", &inner],
    );
    let repository = ProjectId::new(&scratch.repository);
    let listing = scratch
        .cx
        .update(|cx| refresh_project_on_request(repository, cx));
    scratch.finish(listing);
    (outer, inner)
}

fn has_stage(scratch: &Scratch, worktree: &WorktreeId) -> bool {
    scratch.cx.read(|cx| stage_of(worktree, cx).is_some())
}

#[test]
fn a_removal_refused_over_a_worktree_inside_tells_the_helper_and_hands_the_worktree_back() {
    let mut scratch = scratch();
    let (outer, inner) = worktree_holding_another(&mut scratch);

    let refused = scratch.remove(&WorktreeId::new(&outer));

    let Err(RemovalFailure::Refused(AlertWords { title, message })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(title, HOLDS_OTHER_WORK);
    assert!(message.contains(&inner), "{message}");
    assert!(!has_stage(&scratch, &WorktreeId::new(&outer)));
}

#[test]
fn a_refused_removal_is_an_alert_over_whichever_worktree_is_in_view() {
    let mut scratch = scratch();
    let (outer, inner) = worktree_holding_another(&mut scratch);
    let repository = WorktreeId::new(&scratch.repository);
    scratch.cx.update(|cx| {
        change(cx, |store| {
            store.set_confirms_worktree_removal(false);
            store.set_deletes_branch_with_worktree(true);
            store.select_worktree(Some(&repository));
        });
    });
    let window = show_window_in(&mut scratch.cx);
    window
        .update(&mut scratch.cx, |workspace, window, cx| {
            ask_to_remove(
                WorktreeId::new(&outer),
                workspace.panes().clone(),
                window,
                cx,
            );
        })
        .unwrap();

    scratch.until(|cx| cx.has_pending_prompt());

    let (title, message) = scratch.cx.pending_prompt().unwrap();
    assert_eq!(title, HOLDS_OTHER_WORK);
    assert!(message.contains(&inner), "{message}");
    assert!(outer.exists() && !has_stage(&scratch, &WorktreeId::new(&outer)));
}
