//! What a create and a removal say where their host's connection drops partway, over real git.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use std::path::{Path, PathBuf};

use gpui::Task;
use multishell_core::model::settings::ProjectSettings;
use multishell_daemon::test_support::LinkedDaemon;
use multishell_git::BranchDeletion;
use multishell_test_support::scratch::write_script;

use super::removal::{RemovalFailure, RemovalNotice, RemovalOrder, remove_worktree};
use super::stages::{Stage, WorktreeStages, stage_of};
use super::{CreationFailure, create_worktree};
use crate::alert_words::AlertWords;
use crate::scratch_project::{
    DROPPED, Scratch, cut_link, cut_once_begun, git, host_not_connected, let_go, scratch_on_a_host,
    stall_link, waiting_script,
};
use crate::workspace_state::{change, saved_workspace};

fn set_settings(scratch: &mut Scratch, set: impl FnOnce(&mut ProjectSettings)) {
    let project = ProjectId::new(&scratch.repository);
    scratch.cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let mut settings = workspace.project(&project).unwrap().settings.clone();
        set(&mut settings);
        change(cx, |store| store.set_project_settings(&project, settings));
    });
}

fn start_removing(
    scratch: &mut Scratch,
    worktree: &WorktreeId,
) -> Task<Result<Vec<RemovalNotice>, RemovalFailure>> {
    let order = RemovalOrder {
        worktree: worktree.clone(),
        branch: Some("feat".to_owned()),
        deletes_branch: Some(BranchDeletion::Forced),
        moves_to_trash: false,
    };
    scratch.cx.update(|cx| remove_worktree(order, cx))
}

fn is_listed_by_git(repository: &Path, worktree: &Path) -> bool {
    git(repository, &["worktree", "list", "--porcelain"])
        .contains(&format!("worktree {}", worktree.display()))
}

fn has_stage(scratch: &Scratch, worktree: &WorktreeId) -> bool {
    scratch.cx.read(|cx| stage_of(worktree, cx).is_some())
}

#[test]
fn an_add_cut_off_says_the_host_may_finish_it_without_the_apps_part_and_the_host_does() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let hook = scratch.repository.join(".git/hooks/post-checkout");
    write_script(&waiting_script(&scratch), &hook).unwrap();
    let order = scratch.order("feat");
    let creating = scratch
        .cx
        .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));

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
    scratch.until(|_| is_listed_by_git(&repository, &folder) && folder.join(".git").exists());
}

#[test]
fn a_create_cut_off_before_gits_add_blames_the_connection_and_not_its_hook() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let script = waiting_script(&scratch);
    set_settings(&mut scratch, |it| it.pre_create_hook = script);
    let order = scratch.order("feat");
    let creating = scratch
        .cx
        .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));

    cut_once_begun(&mut scratch, &daemon);

    let failure = scratch.finish(creating).unwrap_err();
    assert_eq!(failure, CreationFailure::HostAway(host_not_connected()));
    let_go(&scratch);
}

#[test]
fn a_create_cancelled_in_its_hook_as_the_host_goes_ends_as_cancelled() {
    let (mut scratch, daemon) = scratch_on_a_host();
    let script = waiting_script(&scratch);
    set_settings(&mut scratch, |it| it.pre_create_hook = script);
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
    set_settings(&mut scratch, |it| it.pre_delete_hook = script);
    let removing = start_removing(&mut scratch, &WorktreeId::new(&worktree));

    cut_once_begun(&mut scratch, &daemon);

    let removed = scratch.finish(removing);
    assert_eq!(removed, Err(RemovalFailure::Refused(host_not_connected())));
    assert!(worktree.exists() && !has_stage(&scratch, &WorktreeId::new(&worktree)));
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
    set_settings(&mut scratch, |it| it.pre_delete_hook = "true".to_owned());
    cut_as_git_removes(&mut scratch, daemon, worktree.clone());

    let removing = start_removing(&mut scratch, &WorktreeId::new(&worktree));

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
    set_settings(&mut scratch, |it| it.post_delete_hook = script);
    let removing = start_removing(&mut scratch, &WorktreeId::new(&worktree));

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
