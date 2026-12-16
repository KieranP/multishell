//! Which hooks a removal over real git runs, and where, and which branches go
//! with their worktrees.

use std::path::{Path, PathBuf};

use multishell_daemon::{BranchDeletion, BranchServices, DefaultBranchName, PullRequestState};

use super::removal::{RemovalFailure, RemovalNotice, RemovalOrder, remove_worktree};
use crate::git_state::hear_default_branch_for_test;
use crate::scratch_project::{Scratch, git, git_output, scratch};
use crate::services::{self, hear_branch_for_test};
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

/// `feat` as a squash merge leaves it: its commit is not in `main`, and its
/// pull request merged with that commit as its head.
struct SquashMerged {
    scratch: Scratch,
    worktree: PathBuf,
    services: BranchServices,
}

fn commit_in(worktree: &Path, message: &str) -> String {
    git(worktree, &["commit", "-q", "--allow-empty", "-m", message]);
    git_output(worktree, &["rev-parse", "HEAD"])
}

impl SquashMerged {
    fn new() -> SquashMerged {
        let mut scratch = scratch();
        let worktree = scratch.create("feat");
        let head = commit_in(&worktree, "squashed on the host");
        let mut pull_request = services::samples::pull_request(9, PullRequestState::Merged);
        pull_request.head_commit.clone_from(&head);
        let services = BranchServices {
            local_tip: Some(head),
            pull_request: Some(pull_request),
            ..BranchServices::default()
        };
        SquashMerged {
            scratch,
            worktree,
            services,
        }
    }

    /// Removed as the dialog's Remove Worktree and Branch does.
    fn remove_with_branch(&mut self) -> Vec<RemovalNotice> {
        let project = self.scratch.repository.clone();
        let (worktree, services) = (self.worktree.clone(), self.services.clone());
        let removing = self.scratch.cx.update(|cx| {
            let trunk = DefaultBranchName {
                short_name: "main".to_owned(),
                name_without_remote: "main".to_owned(),
            };
            hear_default_branch_for_test(project, Some(trunk), cx);
            let workspace = saved_workspace(cx).unwrap();
            let listed = workspace.worktree(&worktree).unwrap().clone();
            hear_branch_for_test(&listed, services, cx);
            let order = RemovalOrder {
                worktree,
                deletes_branch: Some(BranchDeletion::Merged),
                force: true,
            };
            remove_worktree(order, cx)
        });
        let notices = self.scratch.finish(removing).unwrap();
        assert!(!self.worktree.exists());
        notices
    }

    fn branch_tip(&self) -> String {
        let repository = &self.scratch.repository;
        let format = "--format=%(objectname)";
        git_output(repository, &["branch", "--list", format, "feat"])
    }
}

#[test]
fn a_squash_merged_branch_at_its_pull_requests_head_goes_with_its_worktree_unasked() {
    let mut merged = SquashMerged::new();

    assert_eq!(merged.remove_with_branch(), []);

    assert_eq!(merged.branch_tip(), "");
}

#[test]
fn a_commit_made_since_the_services_were_read_keeps_the_branch_and_offers_to_force_it() {
    let mut merged = SquashMerged::new();
    let late = commit_in(&merged.worktree, "late");

    let notices = merged.remove_with_branch();

    assert_eq!(merged.branch_tip(), late);
    let offered = notices[0].force_deletion.as_ref().unwrap();
    assert_eq!(offered.force_only_at_tip.as_ref(), Some(&late));
}

#[test]
fn a_commit_made_by_a_hook_once_the_removal_has_begun_keeps_the_branch() {
    for stage in ["pre", "post"] {
        let mut merged = SquashMerged::new();
        let new_commit = "$(git -c user.name=t -c user.email=t@example.com commit-tree \
                          -p feat -m late feat^{tree})";
        let commit = format!(
            "git -C {} update-ref refs/heads/feat {new_commit}",
            merged.scratch.repository.display()
        );
        let (pre_delete, post_delete) = if stage == "pre" {
            (commit.as_str(), "")
        } else {
            ("", commit.as_str())
        };
        set_delete_hooks(&mut merged.scratch, pre_delete, post_delete);
        let head = merged.branch_tip();

        let notices = merged.remove_with_branch();

        let kept_at = merged.branch_tip();
        assert!(!kept_at.is_empty() && kept_at != head, "{stage}");
        assert!(notices[0].force_deletion.is_some(), "{stage}");
    }
}

#[test]
fn a_branch_whose_pull_request_is_no_proof_is_kept_where_git_sees_it_unmerged() {
    let change_to_no_proof: [fn(&mut BranchServices); 2] = [
        |it| it.pull_request.as_mut().unwrap().base_branch = "stack".to_owned(),
        |it| it.pull_request = None,
    ];
    for change in change_to_no_proof {
        let mut merged = SquashMerged::new();
        change(&mut merged.services);
        let head = merged.branch_tip();

        let notices = merged.remove_with_branch();

        assert_eq!(merged.branch_tip(), head);
        assert!(notices[0].message.contains("not fully merged"));
    }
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
