use std::path::{Path, PathBuf};

use super::*;
use crate::git::branch_scan::scan_branches;
use crate::git::test_repository::{git_for_tests, git_in, repository};

const FIRST: &str = "a621d32e17f5d6e0834f751f59a909aa98abe902";
const SECOND: &str = "7a5b0c2c63a767f840f4fdac70999f0400b9a3c6";
const THIRD: &str = "e4edd1eb5a49409362ada68b85768f06f348920b";

fn work(text: &str) -> bool {
    reflog_shows_work(
        &text
            .replace("{1}", FIRST)
            .replace("{2}", SECOND)
            .replace("{3}", THIRD),
    )
}

fn commit(top: &Path, file: &str, content: &str, message: &str) {
    std::fs::write(top.join(file), content).unwrap();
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

/// A worktree beside `top` on a new branch cut from main.
fn linked_worktree(top: &Path, branch: &str) -> PathBuf {
    let folder = top.with_file_name(branch);
    git_in(
        top,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            folder.to_str().unwrap(),
        ],
    );
    folder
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
fn a_reflog_says_whether_work_was_ever_made_on_the_branch() {
    assert!(!work("{1} branch: Created from main\n"));
    assert!(!work(
        "{2} merge origin/main: Fast-forward\n{1} branch: Created from main"
    ));
    assert!(!work(
        "{2} pull -q --rebase origin main: Fast-forward\n{1} branch: Created from main"
    ));
    assert!(!work(
        "{2} reset: moving to origin/main\n{1} branch: Created from main"
    ));
    assert!(!work(""));
    assert!(work("{2} commit: my work\n{1} branch: Created from main"));
    assert!(work("{2} commit (amend): my work, amended\n"));
    assert!(work(
        "{3} pull --rebase origin main (finish): refs/heads/feat onto {2}\n"
    ));
    assert!(work(
        "{2} merge origin/main: Merge made by the 'ort' strategy.\n"
    ));
    assert!(work("{2} something a later git writes: whatever it says\n"));
    assert!(work("{2} commit: Fast-forward\n"));
    assert!(!work("{2} fetch -q origin main:feat: storing head\n"));
    assert!(!work("{2} fetch origin main:feat: fast-forward\n"));
    assert!(!work("{1} clone: from /tmp/origin.git\n"));
}

#[test]
fn a_line_separator_inside_a_ref_name_is_not_a_line_break() {
    assert!(!work(
        "{2} merge origin/fe\u{2028}at: Fast-forward\n{1} branch: Created from main\r\n"
    ));
}

#[test]
fn a_renamed_or_copied_branch_with_no_commits_of_its_own_has_no_work() {
    assert!(!work(
        "{1} Branch: renamed refs/heads/feat-a to refs/heads/feat-b\n{1} branch: Created from main"
    ));
    assert!(!work(
        "{1} Branch: copied refs/heads/feat-a to refs/heads/feat-b\n{1} branch: Created from main"
    ));
    assert!(work(
        "{2} Branch: renamed refs/heads/feat-a to refs/heads/feat-b\n{2} commit: own\n\
         {1} branch: Created from main"
    ));
}

#[test]
fn a_rebase_that_replayed_nothing_is_an_arrival() {
    assert!(!work(
        "{2} rebase (finish): refs/heads/feat onto {2}\n{1} branch: Created from main"
    ));
    assert!(work(
        "{3} rebase (finish): refs/heads/feat onto {2}\n{2} commit: own\n{1} branch: Created from main"
    ));
    assert!(!work("{2} rebase -i (finish): refs/heads/feat onto {2}\n"));
    assert!(work("{2} rebase (finish): refs/heads/feat onto\n"));
    assert!(work(&format!(
        "{SECOND} rebase (finish): refs/heads/feat onto {}\n",
        &SECOND[..7]
    )));
    assert!(work("{2} rebase (start): checkout main\n"));
    assert!(!work("{2} merge finished: Fast-forward\n"));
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
    let (_scratch, top) = repository();
    with_origin(&top);
    git_in(&top, &["checkout", "-q", "-b", "squashed"]);
    commit(&top, "squashed.txt", "a\n", "work");
    commit(&top, "squashed-too.txt", "b\n", "more work");
    git_in(&top, &["push", "-q", "-u", "origin", "squashed"]);
    git_in(&top, &["checkout", "-q", "main"]);
    std::fs::write(top.join("squashed.txt"), "a\n").unwrap();
    std::fs::write(top.join("squashed-too.txt"), "b\n").unwrap();
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "squashed (#1)"]);
    git_in(&top, &["push", "-q", "origin", "main", ":squashed"]);
    git_in(&top, &["fetch", "-q", "--prune"]);

    assert_eq!(
        state_of(&top, "squashed").await,
        merged_by(MergeEvidence::UpstreamGone, "origin/main")
    );

    git_in(&top, &["checkout", "-q", "squashed"]);
    commit(&top, "squashed.txt", "a\nand more\n", "carrying on");

    assert_eq!(state_of(&top, "squashed").await, Some(MergeState::Unmerged));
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
