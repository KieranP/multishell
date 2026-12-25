//! Which hooks a removal over real git runs, and where, and which branches go
//! with their worktrees.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use std::path::{Path, PathBuf};
use std::process::Command;

use gpui::{App, TestAppContext, WindowHandle};
use multishell_daemon::worktrees::AskedDeletion;
use multishell_git::BranchDeletion;
use multishell_services::{BranchServices, PullRequestState};

use super::refresh::refresh_project;
use super::removal::{RemovalFailure, RemovalNotice, RemovalOrder, remove_worktree};
use super::stages::{self, Stage, stage_of};
use crate::alerts::alerts_before_window_for_test;
use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
use crate::scratch_project::{Scratch, git, scratch};
use crate::services::{self, hear_branch_for_test};
use crate::workspace::Workspace;
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, saved_workspace};

fn set_delete_hooks(scratch: &mut Scratch, pre_delete: &str, post_delete: &str) {
    let project = ProjectId::new(&scratch.repository);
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
    git(repository, &["worktree", "list", "--porcelain"])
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
    git(worktree, &["rev-parse", "HEAD"])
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
        let project = ProjectId::new(&self.scratch.repository);
        let (worktree, services) = (WorktreeId::new(&self.worktree), self.services.clone());
        let removing = self.scratch.cx.update(|cx| {
            let trunk = default_branch_for_test("main");
            hear_default_branch_for_test(project, Some(trunk), cx);
            let workspace = saved_workspace(cx).unwrap();
            let listed = workspace.worktree(&worktree).unwrap().clone();
            hear_branch_for_test(&listed, services, cx);
            let order = RemovalOrder {
                worktree,
                branch: listed.branch,
                deletes_branch: Some(BranchDeletion::Merged),
                moves_to_trash: false,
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
        git(repository, &["branch", "--list", format, "feat"])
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
    assert_eq!(offered.deletion, AskedDeletion::ForcedAt(late));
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
        assert!(notices[0].words.message.contains("not fully merged"));
    }
}

#[test]
fn a_stopped_post_delete_hook_says_so_with_what_it_printed_and_that_the_branch_was_kept() {
    for (says, reported) in [
        ("echo pushing; ", "pushing\n\nStopped by you."),
        ("", "Stopped by you and printed nothing."),
    ] {
        let mut scratch = scratch();
        let worktree = scratch.create("feat");
        let post_delete = format!("{says}{}; sleep 60", scratch.marking("post"));
        set_delete_hooks(&mut scratch, "", &post_delete);
        let order = RemovalOrder {
            worktree: WorktreeId::new(&worktree),
            branch: Some("feat".to_owned()),
            deletes_branch: Some(BranchDeletion::Forced),
            moves_to_trash: false,
        };
        let removing = scratch.cx.update(|cx| remove_worktree(order, cx));
        let mark = scratch.root.join("post");
        scratch.until(|_| mark.exists());
        scratch
            .cx
            .update(|cx| stages::cancel(&WorktreeId::new(&worktree), cx));

        let notices = scratch.finish(removing).unwrap();

        let words = notices.first().map(|it| it.words.clone()).unwrap();
        assert_eq!(words.title, "Worktree removed, but its hook was stopped");
        assert_eq!(
            words.message,
            format!("{reported}\n\nThe branch feat was kept.")
        );
        let branches = git(&scratch.repository, &["branch", "--list", "feat"]);
        assert_eq!(branches, "feat");
    }
}

#[test]
fn a_worktree_removed_in_a_terminal_during_its_hook_stops_the_hook_and_says_nothing() {
    for is_removing in [true, false] {
        let mut scratch = scratch();
        let (project, hook_id) = (scratch.repository.clone(), scratch.root.join("hook"));
        let hook = format!("echo $$ > {}; exec sleep 600", hook_id.display());
        let (made, removing) = if is_removing {
            let made = scratch.create("feat");
            set_delete_hooks(&mut scratch, &hook, "");
            let order = RemovalOrder {
                worktree: WorktreeId::new(&made),
                branch: Some("feat".to_owned()),
                deletes_branch: Some(BranchDeletion::Forced),
                moves_to_trash: false,
            };
            let removing = scratch.cx.update(|cx| remove_worktree(order, cx));
            (made, Some(removing))
        } else {
            scratch.set_own_hook(&hook);
            (
                scratch
                    .create_in_hand(scratch.order("feat"))
                    .id
                    .to_path_buf(),
                None,
            )
        };
        let read_id = || std::fs::read_to_string(&hook_id).unwrap_or_default();
        scratch.until(|_| read_id().ends_with('\n'));

        let folder = made.to_str().unwrap();
        git(&project, &["worktree", "remove", "--force", folder]);
        let listing = scratch
            .cx
            .update(|cx| refresh_project(ProjectId::new(&project), cx));
        scratch.finish(listing);

        let hook = read_id();
        scratch.until(|_| !is_running(hook.trim()));
        if let Some(removing) = removing {
            assert_eq!(scratch.finish(removing), Err(RemovalFailure::Stopped));
        }
        scratch.cx.run_until_parked();
        scratch.cx.update(|cx| {
            assert!(stage_of(&WorktreeId::new(made), cx).is_none());
            assert_eq!(alerts_before_window_for_test(cx), []);
        });
        let branches = git(&project, &["branch", "--list", "feat"]);
        assert_eq!(branches, "feat", "{is_removing}");
    }
}

fn is_running(process: &str) -> bool {
    let asked = Command::new("kill").args(["-0", process]).output().unwrap();
    asked.status.success()
}

#[test]
fn a_cancel_before_anything_is_removed_keeps_the_checkout_or_stale_record_and_its_branch() {
    for is_replaced in [false, true] {
        let mut scratch = scratch();
        let made = scratch.create("feat");
        mark_both_delete_hooks(&mut scratch);
        if is_replaced {
            std::fs::remove_dir_all(&made).unwrap();
            std::fs::create_dir(&made).unwrap();
        }
        let order = RemovalOrder {
            worktree: WorktreeId::new(&made),
            branch: Some("feat".to_owned()),
            deletes_branch: Some(BranchDeletion::Forced),
            moves_to_trash: false,
        };

        let removing = scratch.cx.update(|cx| {
            let removing = remove_worktree(order, cx);
            stages::cancel(&WorktreeId::new(&made), cx);
            removing
        });
        let removed = scratch.finish(removing);

        assert_eq!(removed, Err(RemovalFailure::Stopped), "{is_replaced}");
        assert!(made.exists());
        assert!(!scratch.ran("pre") && !scratch.ran("post"));
        assert!(is_listed(&made, &scratch.repository), "{is_replaced}");
        let branches = git(&scratch.repository, &["branch", "--list", "feat"]);
        assert!(branches.ends_with("feat"), "{branches}");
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

        assert_eq!(scratch.remove(&WorktreeId::new(&made)), Ok(()));

        assert!(scratch.ran("pre") && scratch.ran("post"), "{is_gone}");
        assert!(!is_listed(&made, &scratch.repository), "{is_gone}");
    }
}

#[test]
fn the_delete_hooks_of_a_worktree_on_no_branch_are_given_its_whole_commit() {
    let mut scratch = scratch();
    let made = scratch.create("feat");
    let head = git(&made, &["rev-parse", "HEAD"]);
    git(&made, &["checkout", "-q", "--detach"]);
    let (repository, root) = (scratch.repository.clone(), scratch.root.clone());
    let told = scratch
        .cx
        .update(|cx| refresh_project(ProjectId::new(&repository), cx));
    scratch.finish(told);
    let hook = |marker: &str| {
        format!(
            "printf %s \"$MULTISHELL_BRANCH\" > {}",
            root.join(marker).display()
        )
    };
    set_delete_hooks(&mut scratch, &hook("pre"), &hook("post"));

    assert_eq!(scratch.remove(&WorktreeId::new(&made)), Ok(()));

    for marker in ["pre", "post"] {
        assert_eq!(std::fs::read_to_string(root.join(marker)).unwrap(), head);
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
        worktree: WorktreeId::new(&made),
        branch: Some("feat".to_owned()),
        deletes_branch: Some(BranchDeletion::Merged),
        moves_to_trash: false,
    };
    let removing = scratch.cx.update(|cx| remove_worktree(order, cx));
    assert_eq!(scratch.finish(removing), Ok(Vec::new()));

    assert!(!scratch.ran("pre") && !scratch.ran("post"));
    assert!(made.join("notes.txt").exists());
    assert!(!is_listed(&made, &scratch.repository));
    assert_eq!(git(&scratch.repository, &["branch", "--list", "feat"]), "");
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

    let refused = scratch.remove(&WorktreeId::new(&made));

    assert!(
        matches!(&refused, Err(RemovalFailure::Refused(words))
            if words.message.contains(inner)),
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

    assert_eq!(scratch.remove(&WorktreeId::new(&made)), Ok(()));

    assert!(made.exists());
    assert!(!is_listed(&made, &scratch.repository));
    assert!(!scratch.ran("post"));
}

#[test]
fn a_checkout_back_during_the_pre_delete_hook_is_refused_over_the_worktree_inside_it() {
    let mut scratch = scratch();
    let made = scratch.create("outer");
    let inner = made.join("inner");
    let inner = inner.to_str().unwrap();
    git(
        &scratch.repository,
        &["worktree", "add", "-q", "-b", "inner", inner],
    );
    let unmounted = scratch.root.join("unmounted");
    std::fs::rename(&made, &unmounted).unwrap();
    let pre_delete = format!("mv '{}' '{}'", unmounted.display(), made.display());
    set_delete_hooks(&mut scratch, &pre_delete, "");

    let refused = scratch.remove(&WorktreeId::new(&made));

    assert!(
        matches!(&refused, Err(RemovalFailure::Refused(words))
            if words.message.contains(inner)),
        "{refused:?}"
    );
    assert!(made.join("inner/.git").exists());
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

    assert_eq!(scratch.remove(&WorktreeId::new(&made)), Ok(()));

    assert!(!made.exists());
    assert!(scratch.ran("post"));
}

#[test]
fn a_removal_trashes_or_deletes_as_its_order_says_though_the_setting_has_changed_since() {
    let mut scratch = scratch();
    let worktree = scratch.create("feat");
    let order = RemovalOrder {
        worktree: WorktreeId::new(&worktree),
        branch: Some("feat".to_owned()),
        deletes_branch: None,
        moves_to_trash: true,
    };
    let (removing, stage) = scratch.cx.update(|cx| {
        assert!(!saved_workspace(cx).unwrap().trashes_removed_worktrees);
        let removing = remove_worktree(order, cx);
        (
            removing,
            stage_of(&WorktreeId::new(&worktree), cx).unwrap().stage,
        )
    });
    drop(removing);

    let moves_to_trash = true;
    assert_eq!(stage, Stage::RemovingWorktree { moves_to_trash });
    assert!(worktree.exists());
}

fn type_a_name(worktree: &WorktreeId, scratch: &mut Scratch) -> WindowHandle<Workspace> {
    let window = show_window_in(&mut scratch.cx);
    window
        .update(&mut scratch.cx, |workspace, window, cx| {
            window.activate_window();
            workspace.sidebar().clone().update(cx, |sidebar, cx| {
                sidebar.rename_for_test(worktree, window, cx);
            });
        })
        .unwrap();
    scratch.cx.run_until_parked();
    scratch.cx.simulate_input(window.into(), "Typed");
    window
}

fn worktree_being_named(
    window: WindowHandle<Workspace>,
    cx: &mut TestAppContext,
) -> Option<WorktreeId> {
    let named = window.read_with(cx, |workspace, cx| {
        workspace.sidebar().read(cx).worktree_being_named().cloned()
    });
    named.unwrap()
}

#[test]
fn a_worktrees_name_field_goes_unsaved_as_its_removal_begins_though_a_hook_then_refuses_it() {
    let mut scratch = scratch();
    let worktree = scratch.create("feat");
    set_delete_hooks(&mut scratch, "exit 1", "");
    let window = type_a_name(&WorktreeId::new(&worktree), &mut scratch);
    let named = worktree_being_named(window, &mut scratch.cx);
    assert_eq!(named.as_ref(), Some(&WorktreeId::new(&worktree)));

    let refused = scratch.remove(&WorktreeId::new(&worktree));

    assert!(matches!(refused, Err(RemovalFailure::Vetoed(_))));
    assert_eq!(worktree_being_named(window, &mut scratch.cx), None);
    let names = |cx: &App| saved_workspace(cx).unwrap().custom_worktree_names.len();
    assert_eq!(scratch.cx.read(names), 0);
}

#[test]
fn a_worktrees_name_field_goes_with_it_as_it_is_removed_outside_the_app() {
    let mut scratch = scratch();
    let project = ProjectId::new(&scratch.repository);
    let worktree = scratch.create("feat");
    let window = type_a_name(&WorktreeId::new(&worktree), &mut scratch);
    let list_again = |scratch: &mut Scratch| {
        let listing = scratch.cx.update(|cx| refresh_project(project.clone(), cx));
        scratch.finish(listing);
    };

    let folder = worktree.to_str().unwrap();
    git(&project, &["worktree", "remove", folder]);
    list_again(&mut scratch);
    assert_eq!(worktree_being_named(window, &mut scratch.cx), None);

    git(&project, &["worktree", "add", "-q", folder, "feat"]);
    list_again(&mut scratch);
    assert_eq!(worktree_being_named(window, &mut scratch.cx), None);
    let is_unnamed = scratch.cx.read(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        assert!(workspace.worktree(&WorktreeId::new(&worktree)).is_some());
        !workspace
            .custom_worktree_names
            .contains_key(&WorktreeId::new(&worktree))
    });
    assert!(is_unnamed);
}
