//! Where a create that names no start point begins, over real git.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use std::path::Path;

use gpui::App;
use multishell_test_support::scratch::shell_wait_for;

use super::creation::CreationFailure;
use super::stages::{self, Stage};
use super::{BranchChoice, NewWorktree, create_worktree};
use crate::detail_cover::{DetailCover, cover_detail, shown_cover};
use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
use crate::test_support::scratch_project::{
    Scratch, git, make_branches_unlistable, scratch, scratch_on_a_host,
};
use crate::workspace::worktree_in_view;
use crate::workspace_state::change;

/// A remote whose `main` is where the scratch repository's is now.
fn publish_main(scratch: &Scratch) {
    let repository = &scratch.repository;
    git(repository, &["config", "branch.autoSetupMerge", "true"]);
    git(repository, &["remote", "add", "origin", "."]);
    git(repository, &["fetch", "-q", "origin"]);
}

fn upstream_of(branch: &str, repository: &Path) -> String {
    let reference = format!("refs/heads/{branch}");
    git(
        repository,
        &["for-each-ref", "--format=%(upstream)", &reference],
    )
}

#[test]
fn a_create_naming_no_start_point_holds_the_local_default_branchs_unpushed_commits() {
    let mut scratch = scratch();
    publish_main(&scratch);
    git(
        &scratch.repository,
        &["commit", "-q", "--allow-empty", "-m", "unpushed"],
    );

    let made = scratch.create("feat");

    assert_eq!(git(&made, &["log", "-1", "--format=%s"]), "unpushed");
    assert_eq!(upstream_of("feat", &scratch.repository), "");
}

#[test]
fn a_create_naming_no_start_point_tracks_the_remotes_default_branch_where_no_local_one_is_left() {
    let mut scratch = scratch();
    publish_main(&scratch);
    git(&scratch.repository, &["checkout", "-q", "-b", "other"]);
    git(
        &scratch.repository,
        &["commit", "-q", "--allow-empty", "-m", "other work"],
    );
    git(&scratch.repository, &["branch", "-q", "-D", "main"]);

    let made = scratch.create("feat");

    assert_eq!(git(&made, &["log", "-1", "--format=%s"]), "first");
    assert_eq!(
        upstream_of("feat", &scratch.repository),
        "refs/remotes/origin/main"
    );
}

#[test]
fn a_create_starts_on_the_default_branch_scanned_before_where_git_cannot_list_the_branches() {
    let mut scratch = scratch();
    let repository = ProjectId::new(&scratch.repository);
    git(&repository, &["checkout", "-q", "-b", "other"]);
    git(
        &repository,
        &["commit", "-q", "--allow-empty", "-m", "other work"],
    );
    make_branches_unlistable(&repository);
    scratch.cx.update(|cx| {
        let scanned = Some(default_branch_for_test("main"));
        hear_default_branch_for_test(repository, scanned, cx);
    });

    let made = scratch.create("feat");

    assert_eq!(git(&made, &["log", "-1", "--format=%s"]), "first");
}

#[test]
fn a_start_point_named_before_the_default_branch_is_known_tracks_only_that_branch() {
    let mut scratch = scratch();
    publish_main(&scratch);
    git(&scratch.repository, &["branch", "release"]);
    git(&scratch.repository, &["fetch", "-q", "origin"]);

    for (branch, start_point, upstream) in [
        ("from-trunk", "origin/main", "refs/remotes/origin/main"),
        ("from-release", "origin/release", ""),
    ] {
        let order = NewWorktree {
            branch: BranchChoice::New {
                typed: branch.to_owned(),
                start_point: Some(start_point.to_owned()),
            },
            ..scratch.order(branch)
        };
        let creating = scratch.start_creating(order);
        scratch.finish(creating).unwrap();

        assert_eq!(upstream_of(branch, &scratch.repository), upstream);
    }
}

#[test]
fn the_worktree_in_view_stays_so_until_git_lists_the_new_one_which_then_takes_its_place() {
    let mut scratch = scratch();
    let in_view = |cx: &App| worktree_in_view(cx).cloned();
    let repository = WorktreeId::new(&scratch.repository);
    let order = scratch.order("feat");
    let (sent, while_created) = std::sync::mpsc::channel::<Option<WorktreeId>>();
    let creating = scratch.cx.update(|cx| {
        change(cx, |store| store.select_worktree(Some(&repository)));
        let claimed = move |_: &WorktreeId, cx: &mut App| sent.send(in_view(cx)).unwrap();
        create_worktree(order, claimed, std::future::pending(), cx)
    });

    let made = scratch.finish(creating).unwrap().id;

    assert_eq!(while_created.try_recv(), Ok(Some(repository)));
    assert_eq!(scratch.cx.read(in_view), Some(made));
}

#[test]
fn a_second_create_at_a_path_being_made_is_refused_before_its_hook_and_the_first_goes_on() {
    let mut scratch = scratch();
    let (runs, gate) = (scratch.root.join("runs"), scratch.root.join("gate"));
    let hook = format!("echo ran >> {}; {}", runs.display(), shell_wait_for(&gate));
    scratch.change_settings(|it| it.pre_create_hook = hook);
    let begin = |scratch: &mut Scratch| {
        let order = scratch.order("feat");
        scratch.start_creating(order)
    };
    let first = begin(&mut scratch);
    scratch.until(|_| runs.exists());

    let second = begin(&mut scratch);
    assert_eq!(scratch.finish(second), Err(CreationFailure::Busy));

    std::fs::write(&gate, "").unwrap();
    assert!(scratch.finish(first).unwrap().id.exists());
    assert_eq!(std::fs::read_to_string(&runs).unwrap(), "ran\n");
}

#[test]
fn a_create_is_refused_where_a_removal_reached_its_folder_by_another_name_while_its_hook_ran() {
    let mut scratch = scratch();
    let (runs, gate) = (scratch.root.join("runs"), scratch.root.join("gate"));
    let hook = format!("echo ran >> {}; {}", runs.display(), shell_wait_for(&gate));
    let project = ProjectId::new(&scratch.repository);
    let alias = scratch.root.join("alias");
    std::os::unix::fs::symlink(&scratch.root, &alias).unwrap();
    scratch.change_settings(|settings| {
        settings.pre_create_hook = hook;
        settings.worktree_directory = Some(alias.join("made").display().to_string());
    });
    let order = scratch.order("feat");
    let creating = scratch.start_creating(order);
    scratch.until(|_| runs.exists());
    let claimed = scratch.cx.read(stages::folders_for_test);
    let [folder] = claimed.as_slice() else {
        panic!("{claimed:?}");
    };
    let by_its_own_name = scratch.root.join(folder.strip_prefix(&alias).unwrap());

    let removing = Stage::RemovingWorktree {
        moves_to_trash: false,
    };
    scratch
        .cx
        .update(|cx| stages::begin(&WorktreeId::new(&by_its_own_name), &project, removing, cx));
    std::fs::write(&gate, "").unwrap();

    let refused = match scratch.finish(creating) {
        Err(CreationFailure::Refused(words)) => words.title,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused, "A removal is still running there");
    assert!(!folder.exists());
}

/// Where the project's worktrees go, under a name git resolves to another.
fn make_worktrees_through_a_link(scratch: &mut Scratch) {
    let alias = scratch.root.join("alias");
    std::os::unix::fs::symlink(&scratch.root, &alias).unwrap();
    let made = alias.join("made").display().to_string();
    scratch.change_settings(|it| it.worktree_directory = Some(made));
}

fn create_on_existing(name: &str, scratch: &mut Scratch) -> Result<WorktreeId, CreationFailure> {
    let order = NewWorktree {
        branch: BranchChoice::Existing(name.to_owned()),
        ..scratch.order(name)
    };
    let creating = scratch.start_creating(order);
    scratch.finish(creating).map(|created| created.id)
}

#[test]
fn a_worktree_checked_out_detached_through_a_link_is_found_by_its_folder() {
    let mut scratch = scratch();
    git(&scratch.repository, &["tag", "v1.0"]);
    make_worktrees_through_a_link(&mut scratch);

    let made = create_on_existing("v1.0", &mut scratch).unwrap();

    assert_eq!(made, WorktreeId::new(scratch.root.join("made/v1.0")));
}

#[test]
fn a_folder_already_listed_by_another_name_is_refused_here_and_left_to_git_on_another_host() {
    let (on_a_host, _daemon) = scratch_on_a_host();
    for (mut scratch, says_it_is_listed) in [(scratch(), true), (on_a_host, false)] {
        make_worktrees_through_a_link(&mut scratch);
        scratch.create("feat");

        let refused = create_on_existing("feat", &mut scratch);

        let Err(CreationFailure::Refused(words)) = refused else {
            panic!("{refused:?}");
        };
        let listed = scratch.root.join("made/feat");
        let expected = format!(
            "{} is already a worktree of this project.",
            listed.display()
        );
        assert_eq!(words.message == expected, says_it_is_listed, "{words:?}");
    }
}

#[test]
fn a_create_that_selects_its_worktree_takes_down_the_cover_and_one_that_does_not_leaves_it() {
    let dashboard = DetailCover::AgentsDashboard;
    for (selects, cover_after) in [(true, None), (false, Some(dashboard))] {
        let mut scratch = scratch();
        let order = NewWorktree {
            selects,
            ..scratch.order("feat")
        };
        let creating = scratch.cx.update(|cx| {
            cover_detail(dashboard, cx);
            create_worktree(order, |_, _| {}, std::future::pending(), cx)
        });

        scratch.finish(creating).unwrap();

        assert_eq!(scratch.cx.read(shown_cover), cover_after, "{selects}");
    }
}
