//! What a create and a removal say where their host's connection drops partway, over real git.

use std::path::PathBuf;

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_git::BranchDeletion;
use multishell_test_support::scratch::write_script;

use super::removal::RemovalFailure;
use super::stages::{Stage, WorktreeStages, has_stage, stage_of};
use super::test_support::is_listed_by_git;
use super::{CreationFailure, create_worktree};
use crate::dialogs::alert_words::AlertWords;
use crate::hosts::{Hosts, LET_GO_AFTER};
use crate::test_support::scratch_project::{
    DROPPED, HOST, Scratch, cut_link, cut_once_begun, host_not_connected, let_go,
    scratch_on_a_host, stall_link, waiting_script,
};
use crate::workspace_state::change;

#[test]
fn an_add_cut_off_says_the_host_may_finish_it_without_the_apps_part_and_the_host_does() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let hook = scratch.repository.join(".git/hooks/post-checkout");
    write_script(&waiting_script(&scratch), &hook).unwrap();
    let order = scratch.order("feat");
    let creating = scratch.start_creating(order);

    cut_once_begun(&mut scratch, &daemon);

    let failure = scratch.finish(creating).unwrap_err();
    let CreationFailure::Refused(AlertWords { title, message }) = failure else {
        panic!("{failure:?}");
    };
    assert_eq!(title, DROPPED);
    let folder = scratch.root.join("repo-worktrees/feat");
    assert_eq!(
        message,
        format!(
            "The host may still finish creating {}, which is listed once the host is back. Its \
             files were not placed and its post-create hook was not run.",
            folder.display()
        )
    );
    let_go(&scratch);
    let repository = scratch.repository.clone();
    scratch.until(|_| is_listed_by_git(&folder, &repository) && folder.join(".git").exists());
}

#[test]
fn a_create_cut_off_before_gits_add_blames_the_connection_and_not_its_hook() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let script = waiting_script(&scratch);
    scratch.change_settings(|it| it.pre_create_hook = script);
    let order = scratch.order("feat");
    let creating = scratch.start_creating(order);

    cut_once_begun(&mut scratch, &daemon);

    let failure = scratch.finish(creating).unwrap_err();
    assert_eq!(failure, CreationFailure::HostAway(host_not_connected()));
    let_go(&scratch);
}

#[test]
fn a_create_cancelled_in_its_hook_as_the_host_goes_ends_as_cancelled() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let script = waiting_script(&scratch);
    scratch.change_settings(|it| it.pre_create_hook = script);
    let order = scratch.order("feat");
    let (cancel, cancelled) = tokio::sync::oneshot::channel::<()>();
    let creating = scratch.cx.update(|cx| {
        let cancelled = async { cancelled.await.unwrap() };
        create_worktree(order, |_, _| {}, cancelled, cx)
    });
    let begun = scratch.root.join("begun");
    scratch.until(|_| begun.exists());

    scratch.cx.update(|cx| stall_link(&daemon, cx));
    cancel.send(()).unwrap();
    scratch.cx.run_until_parked();
    scratch.cx.update(|cx| cut_link(&daemon, cx));

    let failure = scratch.finish(creating).unwrap_err();
    assert_eq!(failure, CreationFailure::Stopped);
    let_go(&scratch);
}

#[test]
fn a_removal_cut_off_in_its_pre_delete_hook_blames_the_connection_and_leaves_no_failed_stage() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    let script = waiting_script(&scratch);
    scratch.change_settings(|it| it.pre_delete_hook = script);
    let removing =
        scratch.start_removing(&WorktreeId::new(&worktree), Some(BranchDeletion::Forced));

    cut_once_begun(&mut scratch, &daemon);

    let removed = scratch.finish(removing);
    assert_eq!(removed, Err(RemovalFailure::Refused(host_not_connected())));
    assert!(
        worktree.exists()
            && !scratch
                .cx
                .read(|cx| has_stage(&WorktreeId::new(&worktree), cx))
    );
    let_go(&scratch);
}

/// Cut as git is asked to remove it, before it can answer.
fn cut_as_git_removes(scratch: &mut Scratch, daemon: LinkedDaemon, worktree: PathBuf) {
    let mut daemon = Some(daemon);
    scratch.cx.update(|cx| {
        cx.observe_global::<WorktreeStages>(move |cx| {
            let stage = stage_of(&WorktreeId::new(&worktree), cx).map(|it| it.stage);
            if matches!(stage, Some(Stage::RemovingWorktree { .. }))
                && let Some(daemon) = daemon.take()
            {
                cut_link(&daemon, cx);
            }
        })
        .detach();
    });
}

#[test]
fn a_removal_cut_off_says_the_host_may_finish_it_with_its_hook_unrun_and_its_branch_left() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    scratch.change_settings(|it| it.pre_delete_hook = "true".to_owned());
    cut_as_git_removes(&mut scratch, daemon, worktree.clone());

    let removing =
        scratch.start_removing(&WorktreeId::new(&worktree), Some(BranchDeletion::Forced));

    let removed = scratch.finish(removing);
    let message = format!(
        "The host may still finish removing {}, which is listed until the host is back. Its \
         post-delete hook was not run and no branch was deleted.",
        worktree.display()
    );
    let words = AlertWords::new(DROPPED.to_owned(), message);
    assert_eq!(removed, Err(RemovalFailure::Refused(words)));
}

#[test]
fn a_removal_cut_off_in_its_post_delete_hook_says_the_hook_may_not_have_ended() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    let script = waiting_script(&scratch);
    scratch.change_settings(|it| it.post_delete_hook = script);
    let removing =
        scratch.start_removing(&WorktreeId::new(&worktree), Some(BranchDeletion::Forced));

    cut_once_begun(&mut scratch, &daemon);

    let notices = scratch.finish(removing).unwrap();
    let words: Vec<AlertWords> = notices.into_iter().map(|it| it.words).collect();
    let message = "The worktree was removed, but its post-delete hook may not have finished.\n\n\
                   The branch feat was kept.";
    let expected = AlertWords::new(DROPPED.to_owned(), message.to_owned());
    assert_eq!(words, [expected]);
    assert!(!worktree.exists());
    let_go(&scratch);
}

#[test]
fn a_removal_keeps_its_host_until_it_ends_though_its_project_has_gone() {
    let (mut scratch, _daemon) = scratch_on_a_host();
    let worktree = scratch.create("feat");
    let script = waiting_script(&scratch);
    scratch.change_settings(|it| it.pre_delete_hook = script);
    let removing = scratch.start_removing(&WorktreeId::new(&worktree), None);
    let begun = scratch.root.join("begun");
    scratch.until(|_| begun.exists());
    let is_kept_past_the_wait = |scratch: &mut Scratch| {
        scratch.cx.run_until_parked();
        scratch.cx.executor().advance_clock(LET_GO_AFTER * 2);
        scratch.cx.run_until_parked();
        scratch.cx.read(|cx| Hosts::state_of(HOST, cx).is_some())
    };

    let project = ProjectId::new(&scratch.repository);
    scratch.cx.update(|cx| {
        change(cx, |store| store.remove_project(&project));
        Hosts::begin_work_on(HOST, cx);
        Hosts::end_work_on(HOST, cx);
    });
    assert!(is_kept_past_the_wait(&mut scratch));

    let_go(&scratch);
    let _removed = scratch.finish(removing);
    assert!(!is_kept_past_the_wait(&mut scratch));
}
