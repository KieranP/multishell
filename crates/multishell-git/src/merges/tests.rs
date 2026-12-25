use std::path::Path;

use super::*;
use crate::branch_scan::scan_branches;
use crate::test_repository::{
    git_for_tests, git_in, linked_worktree, logging_git, repository, write_file,
};

fn commit(top: &Path, file: &str, content: &str, message: &str) {
    write_file(top, file, content);
    git_in(top, &["add", file]);
    git_in(top, &["commit", "-q", "-m", message]);
}

async fn state_of(top: &Path, branch: &str) -> Option<MergeState> {
    let git = git_for_tests();
    let scan = scan_branches(&git, top, None).await.unwrap();
    let slots = merge_read_slots();
    let mut readings = read_merges(&git, top, &[branch.to_owned()], &scan, &slots).await;
    readings.remove(branch).and_then(|reading| reading.state)
}

fn merged_by(evidence: MergeEvidence, into: &str) -> Option<MergeState> {
    Some(MergeState::Merged {
        evidence,
        into: into.to_owned(),
    })
}

/// `top` cloned from a bare origin it pushes main to.
fn with_origin(top: &Path) {
    let origin = top.with_file_name("origin.git");
    git_in(top, &["init", "-q", "--bare", origin.to_str().unwrap()]);
    git_in(top, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git_in(top, &["push", "-q", "-u", "origin", "main"]);
    git_in(top, &["remote", "set-head", "origin", "main"]);
}

#[test]
fn a_branch_is_patch_equivalent_only_when_no_commit_is_still_missing() {
    assert!(every_patch_landed("- ab1\n- cd2\n"));
    assert!(!every_patch_landed("- ab1\n+ cd2\n"));
    assert!(!every_patch_landed("+ ab1\n"));
    assert!(!every_patch_landed(""));
    assert!(!every_patch_landed("\n  \n"));
}

#[tokio::test]
async fn a_branch_merged_with_a_merge_commit_has_landed_as_an_ancestor() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    commit(&tree, "work.txt", "a\n", "work");
    git_in(
        &top,
        &["merge", "-q", "--no-ff", "-m", "merge work", "work"],
    );

    assert_eq!(
        state_of(&top, "work").await,
        merged_by(MergeEvidence::Ancestor, "main")
    );
}

#[tokio::test]
async fn a_branch_just_cut_for_a_new_worktree_is_not_merged() {
    let (_scratch, top) = repository();
    linked_worktree(&top, "fresh");
    commit(&top, "b.txt", "b\n", "second");

    let merged = merged_branches(&git_for_tests(), &top, "refs/heads/main")
        .await
        .unwrap();

    assert!(merged.contains("fresh"));
    assert_eq!(state_of(&top, "fresh").await, Some(MergeState::Unmerged));
}

#[tokio::test]
async fn a_branch_whose_patches_are_already_on_the_base_is_found_by_cherry() {
    let (_scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "rebased"]);
    commit(&top, "rebased.txt", "a\n", "work");
    let picked = git_in(&top, &["rev-parse", "HEAD"]);
    git_in(&top, &["checkout", "-q", "main"]);
    commit(&top, "other.txt", "b\n", "elsewhere");
    git_in(&top, &["cherry-pick", picked.as_str()]);

    assert_eq!(
        state_of(&top, "rebased").await,
        merged_by(MergeEvidence::PatchEquivalent, "main")
    );
}

#[tokio::test]
async fn a_branch_fast_forwarded_onto_the_trunk_has_not_landed() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "behind");
    commit(&top, "trunk.txt", "a\n", "trunk moves on");
    git_in(&tree, &["merge", "-q", "--ff-only", "main"]);

    assert_eq!(state_of(&top, "behind").await, Some(MergeState::Unmerged));
}

#[tokio::test]
async fn a_branch_rebased_onto_the_trunk_with_nothing_of_its_own_has_not_landed() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "rebased");
    commit(&top, "trunk.txt", "a\n", "trunk moves on");
    git_in(&tree, &["rebase", "-q", "main"]);

    assert_eq!(state_of(&top, "rebased").await, Some(MergeState::Unmerged));
}

#[tokio::test]
async fn a_branch_whose_only_commit_is_a_merge_of_the_trunk_is_not_merged() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "merged-in");
    commit(&top, "trunk.txt", "a\n", "trunk moves on");
    git_in(
        &tree,
        &["merge", "-q", "--no-ff", "-m", "merge the trunk", "main"],
    );

    assert_eq!(
        state_of(&top, "merged-in").await,
        Some(MergeState::Unmerged)
    );
}

#[tokio::test]
async fn a_squash_merged_branch_is_badged_until_work_is_committed_after_it() {
    for branch in ["squashed", "named-like-a-folder"] {
        let (_scratch, top) = repository();
        std::fs::create_dir(top.join("named-like-a-folder")).unwrap();
        commit(&top, "named-like-a-folder/notes.md", "a\n", "notes");
        with_origin(&top);
        git_in(&top, &["checkout", "-q", "-b", branch]);
        commit(&top, "squashed.txt", "a\n", "work");
        commit(&top, "squashed-too.txt", "b\n", "more work");
        git_in(&top, &["push", "-q", "-u", "origin", branch]);
        git_in(&top, &["checkout", "-q", "main"]);
        std::fs::write(top.join("squashed.txt"), "a\n").unwrap();
        std::fs::write(top.join("squashed-too.txt"), "b\n").unwrap();
        git_in(&top, &["add", "."]);
        git_in(&top, &["commit", "-q", "-m", "squashed (#1)"]);
        let deleted = format!(":{branch}");
        git_in(&top, &["push", "-q", "origin", "main", &deleted]);
        git_in(&top, &["fetch", "-q", "--prune"]);

        assert_eq!(
            state_of(&top, branch).await,
            merged_by(MergeEvidence::UpstreamGone, "origin/main"),
            "{branch}"
        );

        git_in(&top, &["checkout", "-q", branch, "--"]);
        commit(&top, "squashed.txt", "a\nand more\n", "carrying on");

        assert_eq!(
            state_of(&top, branch).await,
            Some(MergeState::Unmerged),
            "{branch}"
        );
    }
}

#[tokio::test]
async fn a_branch_whose_upstream_was_never_there_is_not_merged() {
    let (_scratch, top) = repository();
    with_origin(&top);
    let tree = linked_worktree(&top, "reused");
    git_in(&top, &["config", "branch.reused.remote", "origin"]);
    git_in(
        &top,
        &["config", "branch.reused.merge", "refs/heads/reused"],
    );

    assert_eq!(state_of(&top, "reused").await, Some(MergeState::Unmerged));

    git_in(&tree, &["commit", "-q", "--allow-empty", "-m", "work"]);

    assert_eq!(state_of(&top, "reused").await, Some(MergeState::Unmerged));
}

#[tokio::test]
async fn a_repository_laid_out_in_columns_still_reads_each_merged_branch() {
    let (_scratch, top) = repository();
    git_in(&top, &["config", "column.ui", "always"]);
    git_in(&top, &["branch", "landed"]);

    let merged = merged_branches(&git_for_tests(), &top, "main")
        .await
        .unwrap();

    assert_eq!(
        merged,
        HashSet::from(["landed".to_owned(), "main".to_owned()])
    );
}

#[tokio::test]
async fn a_branch_named_like_a_folder_or_a_tag_is_judged_by_its_own_commits() {
    let (_scratch, top) = repository();
    std::fs::create_dir(top.join("docs")).unwrap();
    commit(&top, "docs/notes.md", "a\n", "a folder to collide with");
    git_in(&top, &["tag", "release"]);
    for (branch, file) in [("docs", "docs/one.md"), ("release", "one.md")] {
        git_in(&top, &["checkout", "-q", "-b", branch]);
        commit(&top, file, "one\n", "work");
        git_in(&top, &["checkout", "-q", "main"]);
        let local = format!("refs/heads/{branch}");
        git_in(&top, &["merge", "-q", "--no-ff", "-m", "merge", &local]);

        let state = state_of(&top, branch).await;

        assert_eq!(
            state,
            merged_by(MergeEvidence::Ancestor, "main"),
            "{branch}"
        );
    }
}

#[tokio::test]
async fn a_tag_named_like_the_default_branch_lands_nothing() {
    for (base, has_origin) in [("main", false), ("origin/main", true)] {
        let (_scratch, top) = repository();
        if has_origin {
            with_origin(&top);
        }
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        commit(&top, "feat.txt", "a\n", "work");
        git_in(&top, &["checkout", "-q", "main"]);
        git_in(&top, &["tag", base, "feat"]);

        let state = state_of(&top, "feat").await;

        assert_eq!(state, Some(MergeState::Unmerged), "{base}");
    }
}

#[tokio::test]
async fn a_branch_that_landed_and_moved_on_is_unmerged_again() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "feat");
    commit(&tree, "feat.txt", "a\n", "work");
    git_in(&top, &["merge", "-q", "--no-ff", "-m", "merge", "feat"]);
    commit(&tree, "feat.txt", "b\n", "more work");

    assert_eq!(state_of(&top, "feat").await, Some(MergeState::Unmerged));
}

#[tokio::test]
async fn a_bare_repositorys_branch_is_badged_only_once_its_logged_work_has_landed() {
    let (_scratch, top) = repository();
    let bare = top.with_file_name("bare.git");
    let bare_path = bare.to_str().unwrap();
    git_in(&top, &["clone", "-q", "--bare", ".", bare_path]);
    let trunk = top.with_file_name("trunk");
    let trunk_path = trunk.to_str().unwrap();
    git_in(&bare, &["worktree", "add", "-q", trunk_path, "main"]);
    let work = linked_worktree(&bare, "work");
    commit(&trunk, "later.txt", "b\n", "the trunk moves on");

    assert_eq!(state_of(&bare, "work").await, Some(MergeState::Unmerged));

    commit(&work, "work.txt", "a\n", "work");
    git_in(&trunk, &["merge", "-q", "--no-ff", "-m", "merge", "work"]);

    assert_eq!(
        state_of(&bare, "work").await,
        merged_by(MergeEvidence::Ancestor, "main")
    );
}

#[tokio::test]
async fn a_rename_or_an_ignored_submodules_bump_the_base_lacks_is_not_on_it() {
    let (_scratch, top) = repository();
    with_origin(&top);
    let first = git_in(&top, &["rev-parse", "HEAD"]);
    commit(&top, "old.txt", "same\n", "a file to rename");
    let ignoring = "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = all\n";
    commit(&top, ".gitmodules", ignoring, "a submodule ignored");
    let second = git_in(&top, &["rev-parse", "HEAD"]);
    let point_submodule_at = |commit: &str| {
        let entry = format!("160000,{commit},sub");
        git_in(&top, &["update-index", "--add", "--cacheinfo", &entry]);
        git_in(&top, &["commit", "-q", "-m", "point the submodule"]);
    };
    point_submodule_at(&first);
    git_in(&top, &["push", "-q", "origin", "main"]);
    git_in(&top, &["branch", "renames"]);
    git_in(&top, &["branch", "bumps"]);
    git_in(&top, &["checkout", "-q", "renames"]);
    git_in(&top, &["mv", "old.txt", "new.txt"]);
    git_in(&top, &["commit", "-q", "-m", "rename"]);
    git_in(&top, &["checkout", "-q", "bumps"]);
    point_submodule_at(&second);
    git_in(&top, &["push", "-q", "-u", "origin", "renames", "bumps"]);
    git_in(&top, &["checkout", "-q", "main"]);
    commit(&top, "new.txt", "same\n", "the new name alone");
    git_in(
        &top,
        &["push", "-q", "origin", "main", ":renames", ":bumps"],
    );
    git_in(&top, &["fetch", "-q", "--prune"]);

    for branch in ["renames", "bumps"] {
        let state = state_of(&top, branch).await;

        assert_eq!(state, Some(MergeState::Unmerged), "{branch}");
    }
}

#[tokio::test]
async fn a_reflog_or_patch_read_that_fails_gives_its_branch_no_verdict() {
    for failing in ["*'log -g'*", "*cherry*"] {
        let (scratch, top) = repository();
        let tree = linked_worktree(&top, "feat");
        commit(&tree, "feat.txt", "a\n", "work");
        if failing.contains("log") {
            git_in(&top, &["merge", "-q", "--no-ff", "-m", "merge", "feat"]);
        }
        let scan = scan_branches(&git_for_tests(), &top, None).await.unwrap();
        let body = format!("case \"$*\" in {failing}) exit 128;; esac\nexec \"$GIT\" \"$@\"");
        let git = logging_git(scratch.path(), &body);

        let readings =
            read_merges(&git, &top, &["feat".to_owned()], &scan, &merge_read_slots()).await;

        assert_eq!(readings["feat"].state, None, "{failing}");
    }
}

#[tokio::test]
async fn a_failed_first_read_leaves_every_branch_unanswered() {
    let (_scratch, top) = repository();
    linked_worktree(&top, "feat");
    let git = git_for_tests();
    let mut scan = scan_branches(&git, &top, None).await.unwrap();
    scan.default_branch.as_mut().unwrap().full_name = "refs/heads/missing".to_owned();

    let readings = read_merges(&git, &top, &["feat".to_owned()], &scan, &merge_read_slots()).await;

    assert!(readings.is_empty());
}

#[tokio::test]
async fn a_branch_read_waits_for_a_slot_another_projects_reads_hold() {
    let (_scratch, top) = repository();
    linked_worktree(&top, "feat");
    let git = git_for_tests();
    let scan = scan_branches(&git, &top, None).await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let held = slots.clone().acquire_owned().await.unwrap();
    let branches = ["feat".to_owned()];

    let while_held = tokio::time::timeout(
        Duration::from_millis(500),
        read_merges(&git, &top, &branches, &scan, &slots),
    )
    .await;
    drop(held);
    let once_free = read_merges(&git, &top, &branches, &scan, &slots).await;

    assert!(while_held.is_err());
    assert!(once_free.contains_key("feat"));
}
