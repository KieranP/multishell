//! Where a create that names no start point begins, over real git.

use std::path::Path;

use super::{NewWorktree, create_worktree};
use crate::scratch_project::{Scratch, git, git_output, scratch};

/// A remote whose `main` is where the scratch repository's is now.
fn publish_main(scratch: &Scratch) {
    let repository = &scratch.repository;
    git(repository, &["config", "branch.autoSetupMerge", "true"]);
    git(repository, &["remote", "add", "origin", "."]);
    git(repository, &["fetch", "-q", "origin"]);
}

fn upstream_of(branch: &str, repository: &Path) -> String {
    let reference = format!("refs/heads/{branch}");
    git_output(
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

    assert_eq!(git_output(&made, &["log", "-1", "--format=%s"]), "unpushed");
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

    assert_eq!(git_output(&made, &["log", "-1", "--format=%s"]), "first");
    assert_eq!(
        upstream_of("feat", &scratch.repository),
        "refs/remotes/origin/main"
    );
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
            start_point: Some(start_point.to_owned()),
            ..scratch.order(branch)
        };
        let creating = scratch
            .cx
            .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx));
        scratch.finish(creating).unwrap();

        assert_eq!(upstream_of(branch, &scratch.repository), upstream);
    }
}
