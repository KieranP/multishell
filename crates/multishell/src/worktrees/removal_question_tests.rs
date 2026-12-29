//! Which worktree and branch the question before a removal is about, over real git.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use std::path::Path;
use std::time::Duration;

use gpui::{TestAppContext, WindowHandle};
use multishell_core::shared::id::PaneId;
use multishell_daemon::HostStatus;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_platform::beeps_for_test;
use multishell_test_support::wait::poll_until;
use tokio::sync::watch;

use super::ask_to_remove;
use super::refresh::refresh_project_on_request;
use super::removal_requests::is_reading_for_test;
use super::stages::has_stage;
use crate::dialogs::alert_words::AlertWords;
use crate::hosts::Hosts;
use crate::projects::remove_project;
use crate::test_support::scratch_project::{
    HOST, Scratch, cut_link, git, host_not_connected, scratch, scratch_on_a_host,
};
use crate::workspace::Workspace;
use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
use crate::workspace_state::{change, listed_worktree, saved_workspace};

struct Asking {
    scratch: Scratch,
    window: WindowHandle<Workspace>,
}

impl Asking {
    fn new() -> Asking {
        Asking::over(scratch())
    }

    fn over(mut scratch: Scratch) -> Asking {
        let window = show_window_in(&mut scratch.cx);
        Asking { scratch, window }
    }

    fn ask(&mut self, worktrees: &[&WorktreeId]) {
        self.window
            .update(&mut self.scratch.cx, |workspace, window, cx| {
                for worktree in worktrees {
                    let panes = workspace.panes().clone();
                    let row = listed_worktree(worktree, cx).unwrap().row_id();
                    ask_to_remove(row, panes, window, cx);
                }
            })
            .unwrap();
    }

    fn question(&mut self) -> (String, String) {
        self.scratch.until(|cx| cx.has_pending_prompt());
        self.scratch.cx.pending_prompt().unwrap()
    }

    fn alert_up(&self) -> Option<AlertWords> {
        let (title, message) = self.scratch.cx.pending_prompt()?;
        Some(AlertWords::new(title, message))
    }

    fn remove_and_be_offered_force_deletion(&mut self) {
        let answer = "Remove Worktree and Branch";
        self.scratch.cx.simulate_prompt_answer(answer);
        let title = self.question().0;
        assert_eq!(title, "Worktree removed, but branch feat was not deleted");
    }

    fn check_out_new_branch(&mut self, worktree: &Path, branch: &str) {
        git(worktree, &["checkout", "-q", "-b", branch]);
        let repository = ProjectId::new(&self.scratch.repository);
        let listing = self
            .scratch
            .cx
            .update(|cx| refresh_project_on_request(repository, cx));
        self.scratch.finish(listing);
        self.scratch.cx.update(|cx| {
            let listed = saved_workspace(cx)
                .unwrap()
                .worktree(&WorktreeId::new(worktree))
                .unwrap();
            assert_eq!(listed.branch.as_deref(), Some(branch));
        });
    }

    fn branches(&self) -> Vec<String> {
        let format = "--format=%(refname:short)";
        git(&self.scratch.repository, &["branch", "--list", format])
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn the_branch_the_question_named_goes_though_the_worktree_is_on_another_by_the_answer() {
    let mut asking = Asking::new();
    let worktree = asking.scratch.create("feat");
    asking.ask(&[&WorktreeId::new(&worktree)]);
    let (_, message) = asking.question();
    assert!(message.contains("The branch feat is kept unless you remove it too."));

    asking.check_out_new_branch(&worktree, "other");
    let answer = "Remove Worktree and Branch";
    asking.scratch.cx.simulate_prompt_answer(answer);
    asking.scratch.until(|cx| {
        cx.update(|cx| {
            let is_listed = saved_workspace(cx)
                .unwrap()
                .worktree(&WorktreeId::new(&worktree))
                .is_some();
            !is_listed && !has_stage(&WorktreeId::new(&worktree), cx)
        })
    });

    assert!(!worktree.exists());
    assert_eq!(asking.branches(), ["main", "other"]);
}

#[test]
fn the_question_is_worded_from_the_worktree_as_it_is_once_its_status_is_read() {
    let mut asking = Asking::new();
    let worktree = asking.scratch.create("feat");
    let repository = ProjectId::new(&asking.scratch.repository);
    let row = asking.scratch.row(&worktree);
    git(&worktree, &["checkout", "-q", "-b", "other"]);
    asking
        .window
        .update(&mut asking.scratch.cx, |workspace, window, cx| {
            ask_to_remove(row.clone(), workspace.panes().clone(), window, cx);
            let mut listed: Vec<_> = saved_workspace(cx).unwrap().worktrees.clone();
            for it in &mut listed {
                if *it.id() == WorktreeId::new(&worktree) {
                    it.branch = Some("other".to_owned());
                }
            }
            change(cx, |store| {
                store.replace_worktrees(listed, &repository, &Default::default())
            });
        })
        .unwrap();

    let (title, message) = asking.question();

    assert_eq!(title, "Remove worktree other?");
    assert!(
        message.contains("The branch other is kept unless you remove it too."),
        "{message}"
    );
}

#[test]
fn a_worktree_gone_while_its_status_is_read_is_asked_nothing_about() {
    let mut asking = Asking::new();
    let worktree = asking.scratch.create("feat");
    let repository = ProjectId::new(&asking.scratch.repository);
    let row = asking.scratch.row(&worktree);
    asking
        .window
        .update(&mut asking.scratch.cx, |workspace, window, cx| {
            ask_to_remove(row.clone(), workspace.panes().clone(), window, cx);
            let mut listed = saved_workspace(cx).unwrap().worktrees.clone();
            listed.retain(|it| *it.id() != WorktreeId::new(&worktree));
            change(cx, |store| {
                store.replace_worktrees(listed, &repository, &Default::default())
            });
            assert!(is_reading_for_test(&row, cx));
        })
        .unwrap();

    asking
        .scratch
        .until(|cx| !cx.read(|cx| is_reading_for_test(&row, cx)));

    assert!(!asking.scratch.cx.has_pending_prompt());
    assert!(worktree.exists());
}

#[test]
fn of_two_worktrees_asked_about_only_the_last_gets_its_question() {
    let mut asking = Asking::new();
    let first = asking.scratch.create("first");
    let last = asking.scratch.create("last");

    asking.ask(&[&WorktreeId::new(&first), &WorktreeId::new(&last)]);

    assert_eq!(asking.question().0, "Remove worktree last?");
}

#[test]
fn a_detached_removal_with_nothing_to_ask_goes_on_though_another_is_asked_about_meanwhile() {
    let mut asking = Asking::new();
    let pinned = asking.scratch.create("pinned");
    let other = asking.scratch.create("other");
    git(&pinned, &["checkout", "-q", "--detach"]);
    let repository = ProjectId::new(&asking.scratch.repository);
    let listing = asking.scratch.cx.update(|cx| {
        change(cx, |store| store.set_confirms_worktree_removal(false));
        refresh_project_on_request(repository, cx)
    });
    asking.scratch.finish(listing);

    asking.ask(&[&WorktreeId::new(&pinned), &WorktreeId::new(&other)]);

    assert_eq!(asking.question().0, "Remove worktree other?");
    asking.scratch.until(|_| !pinned.exists());
    assert!(other.exists());
}

#[test]
fn a_read_that_lands_under_a_question_already_up_is_silent_and_opens_none_then_or_after() {
    let mut asking = Asking::new();
    let first = asking.scratch.create("first");
    let late = asking.scratch.create("late");
    asking.ask(&[&WorktreeId::new(&first)]);
    asking.question();

    let row = asking.scratch.row(&late);
    asking.ask(&[&row.worktree]);
    asking
        .scratch
        .until(|cx| !cx.read(|cx| is_reading_for_test(&row, cx)));

    assert_eq!(asking.scratch.cx.read(beeps_for_test), 0);
    assert_eq!(asking.question().0, "Remove worktree first?");
    asking.scratch.cx.simulate_prompt_answer("Cancel");
    asking.scratch.cx.run_until_parked();
    assert!(!asking.scratch.cx.has_pending_prompt());
}

#[test]
fn a_removal_asked_for_while_its_host_is_away_says_so_in_place_of_the_question() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    let mut asking = Asking::over(scratch);
    asking.scratch.cx.update(|cx| cut_link(&daemon, cx));

    asking.ask(&[&WorktreeId::new(&worktree)]);
    asking.scratch.cx.run_until_parked();

    assert_eq!(asking.alert_up(), Some(host_not_connected()));
}

/// The question is up over the unmerged branch `feat`, on a host.
fn asked_about_an_unmerged_branch_on_a_host() -> (Asking, LinkedDaemon) {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    let commit = ["commit", "-q", "--allow-empty", "-m", "unmerged"];
    git(&worktree, &commit);
    let mut asking = Asking::over(scratch);
    asking.ask(&[&WorktreeId::new(&worktree)]);
    asking.question();
    (asking, daemon)
}

#[test]
fn a_forced_branch_deletion_is_not_asked_of_this_machine_once_its_hosts_project_is_removed() {
    let (mut asking, daemon) = asked_about_an_unmerged_branch_on_a_host();
    asking.remove_and_be_offered_force_deletion();
    let project = ProjectId::new(&asking.scratch.repository);
    asking.scratch.cx.update(|cx| {
        remove_project(&project, cx);
        cut_link(&daemon, cx);
    });

    asking.scratch.cx.simulate_prompt_answer("Force Deletion");
    asking.scratch.cx.run_until_parked();

    assert_eq!(asking.alert_up(), Some(host_not_connected()));
    assert_eq!(asking.branches(), ["feat", "main"]);
}

#[test]
fn a_forced_branch_deletion_reaches_a_host_whose_project_went_while_it_was_offered() {
    let (mut asking, daemon) = asked_about_an_unmerged_branch_on_a_host();
    let (_status, connected) = watch::channel(HostStatus::Connected(daemon.client));
    asking
        .scratch
        .cx
        .update(|cx| Hosts::follow_for_test(HOST, connected, cx));
    asking.remove_and_be_offered_force_deletion();
    let project = ProjectId::new(&asking.scratch.repository);
    asking.scratch.cx.update(|cx| remove_project(&project, cx));
    asking.scratch.cx.run_until_parked();
    let past_the_wait_for_an_unnamed_host = Duration::from_secs(5);
    let executor = asking.scratch.cx.executor();
    executor.advance_clock(past_the_wait_for_an_unnamed_host);
    asking.scratch.cx.run_until_parked();

    asking.scratch.cx.simulate_prompt_answer("Force Deletion");
    asking.scratch.cx.run_until_parked();

    assert_eq!(asking.alert_up(), None);
    let repository = asking.scratch.repository.clone();
    let branches = ["branch", "--list", "--format=%(refname:short)"];
    asking
        .scratch
        .until(|_| git(&repository, &branches).trim() == "main");
    asking.scratch.until(|cx| {
        cx.executor()
            .advance_clock(past_the_wait_for_an_unnamed_host);
        cx.run_until_parked();
        cx.read(|cx| Hosts::state_of(HOST, cx).is_none())
    });
}

#[test]
fn a_removal_confirmed_once_its_host_has_gone_says_so_and_so_does_a_forced_branch_deletion() {
    for is_removed_first in [false, true] {
        let (mut asking, daemon) = asked_about_an_unmerged_branch_on_a_host();
        if is_removed_first {
            asking.remove_and_be_offered_force_deletion();
        }
        asking.scratch.cx.update(|cx| cut_link(&daemon, cx));

        asking
            .scratch
            .cx
            .simulate_prompt_answer(match is_removed_first {
                true => "Force Deletion",
                false => "Remove Worktree",
            });
        asking.scratch.cx.run_until_parked();

        let alert = asking.alert_up();
        assert_eq!(alert, Some(host_not_connected()), "{is_removed_first}");
    }
}

/// With no daemon until the pane has given up on one, so no shell of the account's starts.
fn window_with_a_shell_less_pane() -> (
    tempfile::TempDir,
    TestAppContext,
    WindowHandle<Workspace>,
    PaneId,
) {
    let (folder, mut store) = store_with_one_project();
    let feature = &WorktreeId::new("/repos/feature");
    let tab = store.open_tab(feature, None, None).unwrap();
    store.select_worktree(Some(feature));
    let (cx, window) = window_over(store);
    cx.executor().allow_parking();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    cx.update(Hosts::start_for_test);
    cx.run_until_parked();
    (folder, cx, window, tab.focused_session_id)
}

#[test]
fn the_question_counts_the_terminals_running_once_the_status_is_read() {
    for starts_during_the_read in [true, false] {
        let (_folder, mut cx, window, session) = window_with_a_shell_less_pane();
        let feature = WorktreeId::new("/repos/feature");
        window
            .update(&mut cx, |workspace, window, cx| {
                let panes = workspace.panes().clone();
                assert!(!panes.read(cx).has_shell(session));
                let pane = panes.read(cx).pane(session).unwrap().clone();
                if !starts_during_the_read {
                    pane.update(cx, |pane, cx| pane.hold_shell_for_test(cx));
                }
                let row = listed_worktree(&feature, cx).unwrap().row_id();
                ask_to_remove(row, panes, window, cx);
                if starts_during_the_read {
                    pane.update(cx, |pane, cx| pane.hold_shell_for_test(cx));
                } else {
                    change(cx, |store| store.close_session(session));
                }
            })
            .unwrap();

        let is_asked = poll_until(Duration::from_secs(60), || {
            cx.run_until_parked();
            cx.has_pending_prompt()
        });

        assert!(is_asked);
        let (_, message) = cx.pending_prompt().unwrap();
        assert_eq!(
            message.contains("1 open terminal will be closed."),
            starts_during_the_read,
            "{message}"
        );
    }
}
