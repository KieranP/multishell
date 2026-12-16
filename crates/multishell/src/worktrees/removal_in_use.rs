//! Which hooks a removal over real git runs, and where.

use std::path::Path;

use multishell_daemon::BranchDeletion;

use super::removal::{RemovalFailure, RemovalOrder, remove_worktree};
use crate::scratch_project::{Scratch, git, git_output, scratch};
use crate::workspace_state::{change, saved_workspace};

fn set_delete_hooks(scratch: &mut Scratch, pre_delete: &str, post_delete: &str) {
    let project = scratch.repository.clone();
    scratch.cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let mut settings = workspace.project(&project).unwrap().settings.clone();
        settings.pre_delete_hook = pre_delete.to_owned();
        settings.post_delete_hook = post_delete.to_owned();
        change(cx, |store| store.set_project_settings(&project, settings));
    });
}

fn mark_both_delete_hooks(scratch: &mut Scratch) {
    let (pre_delete, post_delete) = (scratch.marking("pre"), scratch.marking("post"));
    set_delete_hooks(scratch, &pre_delete, &post_delete);
}

fn is_listed(worktree: &Path, repository: &Path) -> bool {
    git_output(repository, &["worktree", "list", "--porcelain"])
        .lines()
        .any(|line| line.strip_prefix("worktree ").map(Path::new) == Some(worktree))
}

#[test]
fn the_delete_hooks_run_around_the_removal_of_a_checkout_there_or_already_gone() {
    for is_gone in [false, true] {
        let mut scratch = scratch();
        let made = scratch.create("feat");
        mark_both_delete_hooks(&mut scratch);
        if is_gone {
            std::fs::remove_dir_all(&made).unwrap();
        }

        assert_eq!(scratch.remove(&made), Ok(()));

        assert!(scratch.ran("pre") && scratch.ran("post"), "{is_gone}");
        assert!(!is_listed(&made, &scratch.repository), "{is_gone}");
    }
}

#[test]
fn the_delete_hooks_never_run_in_a_folder_that_took_a_stale_records_path_and_the_branch_goes() {
    let mut scratch = scratch();
    let made = scratch.create("feat");
    mark_both_delete_hooks(&mut scratch);
    std::fs::remove_dir_all(&made).unwrap();
    std::fs::create_dir(&made).unwrap();
    std::fs::write(made.join("notes.txt"), "not the worktree's").unwrap();

    let order = RemovalOrder {
        worktree: made.clone(),
        deletes_branch: Some(BranchDeletion::Merged),
        force: false,
    };
    let removing = scratch.cx.update(|cx| remove_worktree(order, cx));
    assert_eq!(scratch.finish(removing), Ok(Vec::new()));

    assert!(!scratch.ran("pre") && !scratch.ran("post"));
    assert!(made.join("notes.txt").exists());
    assert!(!is_listed(&made, &scratch.repository));
    assert_eq!(
        git_output(&scratch.repository, &["branch", "--list", "feat"]),
        ""
    );
}

#[test]
fn a_removal_refused_over_the_worktree_inside_it_never_runs_its_pre_delete_hook() {
    let mut scratch = scratch();
    let made = scratch.create("outer");
    let inner = made.join("inner");
    let inner = inner.to_str().unwrap();
    git(
        &scratch.repository,
        &["worktree", "add", "-q", "-b", "inner", inner],
    );
    mark_both_delete_hooks(&mut scratch);

    let refused = scratch.remove(&made);

    assert!(
        matches!(&refused, Err(RemovalFailure::Refused { message, .. })
            if message.contains(inner)),
        "{refused:?}"
    );
    assert!(made.exists());
    assert!(!scratch.ran("pre") && !scratch.ran("post"));
}

#[test]
fn a_folder_made_by_the_pre_delete_hook_where_the_checkout_had_gone_is_left_with_no_post_hook() {
    let mut scratch = scratch();
    let made = scratch.create("feat");
    let pre_delete = format!("mkdir {}", made.display());
    let post_delete = scratch.marking("post");
    set_delete_hooks(&mut scratch, &pre_delete, &post_delete);
    std::fs::remove_dir_all(&made).unwrap();

    assert_eq!(scratch.remove(&made), Ok(()));

    assert!(made.exists());
    assert!(!is_listed(&made, &scratch.repository));
    assert!(!scratch.ran("post"));
}

#[test]
fn a_worktree_the_pre_delete_hook_makes_inside_a_checkout_already_judged_does_not_refuse_it() {
    let mut scratch = scratch();
    let made = scratch.create("feat");
    let pre_delete = format!(
        "git -C {} worktree add -q --detach {}",
        scratch.repository.display(),
        made.join("inner").display()
    );
    let post_delete = scratch.marking("post");
    set_delete_hooks(&mut scratch, &pre_delete, &post_delete);

    assert_eq!(scratch.remove(&made), Ok(()));

    assert!(!made.exists());
    assert!(scratch.ran("post"));
}
