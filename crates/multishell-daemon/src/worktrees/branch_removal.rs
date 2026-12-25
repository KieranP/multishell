//! A removed worktree's branch, deleted last, after the post-delete hook, so a
//! hook that pushes it still finds it; see docs/design/worktrees/removing.md.

use std::path::{Path, PathBuf};

use multishell_git::{
    BranchDeletion, GitRefusal, LOCAL_PREFIX, branch_tip, current_branch_ref, delete_branch,
    scan_branches,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchRemoval {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub project: PathBuf,
    pub branch: String,
    pub deletion: AskedDeletion,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskedDeletion {
    /// Only where git finds nothing in it another branch lacks.
    Merged,
    Forced,
    /// Forced only while the branch is still at this commit, the one a refusal
    /// showed or a pull request merged; moved since, as `Merged`.
    ForcedAt(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchOutcome {
    Kept,
    Deleted,
    /// With the commit the branch was at.
    NotDeleted {
        refusal: GitRefusal,
        tip: Option<String>,
    },
}

/// The default branch and the one the project's own checkout is on are
/// never deleted, and a failed read of either deletes nothing.
pub(crate) async fn remove_branch(git: &Path, removal: &BranchRemoval) -> BranchOutcome {
    let own_ref = format!("{LOCAL_PREFIX}{}", removal.branch);
    match current_branch_ref(git, &removal.project).await {
        Ok(current) if current.as_deref() != Some(own_ref.as_str()) => {}
        _ => return BranchOutcome::Kept,
    }
    let Some(scan) = scan_branches(git, &removal.project, None).await else {
        return BranchOutcome::Kept;
    };
    if scan
        .default_branch
        .is_some_and(|it| it.name_without_remote == removal.branch)
    {
        return BranchOutcome::Kept;
    }
    let deletion = match &removal.deletion {
        AskedDeletion::Merged => BranchDeletion::Merged,
        AskedDeletion::Forced => BranchDeletion::Forced,
        AskedDeletion::ForcedAt(asked_tip) => {
            match branch_tip(git, &removal.project, &removal.branch).await {
                Some(tip) if tip == *asked_tip => BranchDeletion::Forced,
                _ => BranchDeletion::Merged,
            }
        }
    };
    match delete_branch(git, &removal.project, &removal.branch, deletion).await {
        Ok(()) => BranchOutcome::Deleted,
        Err(refusal) => BranchOutcome::NotDeleted {
            refusal,
            tip: branch_tip(git, &removal.project, &removal.branch).await,
        },
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::has_local_branch;
    use multishell_git::test_repository::{git_for_tests, git_in, logging_git, repository};

    use super::*;

    fn removal(top: &Path, branch: &str, deletion: AskedDeletion) -> BranchRemoval {
        BranchRemoval {
            project: top.to_path_buf(),
            branch: branch.to_owned(),
            deletion,
        }
    }

    #[tokio::test]
    async fn a_merged_branch_is_deleted_and_an_unmerged_one_is_kept_unless_forced() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "merged"]);
        git_in(&top, &["checkout", "-q", "-b", "ahead"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "only here"]);
        git_in(&top, &["checkout", "-q", "main"]);
        let git = git_for_tests();

        let deleted = remove_branch(&git, &removal(&top, "merged", AskedDeletion::Merged)).await;
        let kept = remove_branch(&git, &removal(&top, "ahead", AskedDeletion::Merged)).await;

        assert_eq!(deleted, BranchOutcome::Deleted);
        assert!(
            matches!(&kept, BranchOutcome::NotDeleted { refusal, .. }
                if refusal.to_string().contains("not fully merged")),
            "{kept:?}"
        );
        assert_eq!(has_local_branch(&git, &top, "ahead").await, Some(true));
        assert_eq!(
            remove_branch(&git, &removal(&top, "ahead", AskedDeletion::Forced)).await,
            BranchOutcome::Deleted
        );
    }

    #[tokio::test]
    async fn the_branch_the_projects_checkout_is_on_is_never_deleted() {
        let (_scratch, top) = repository();
        let git = git_for_tests();

        assert_eq!(
            remove_branch(&git, &removal(&top, "main", AskedDeletion::Forced)).await,
            BranchOutcome::Kept
        );
        assert_eq!(has_local_branch(&git, &top, "main").await, Some(true));
    }

    #[tokio::test]
    async fn a_bare_repositorys_own_branch_is_kept_beside_its_tag_or_where_git_cannot_say_it() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "own"]);
        git_in(&top, &["tag", "own"]);
        let bare = scratch.path().join("bare.git");
        git_in(
            &top,
            &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
        );
        git_in(&bare, &["symbolic-ref", "HEAD", "refs/heads/own"]);
        let unsaid = logging_git(
            scratch.path(),
            "case \"$*\" in *symbolic-ref*HEAD) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        for git in [git_for_tests(), unsaid] {
            let outcome = remove_branch(&git, &removal(&bare, "own", AskedDeletion::Forced)).await;

            assert_eq!(outcome, BranchOutcome::Kept, "{git:?}");
            assert_eq!(has_local_branch(&git, &bare, "own").await, Some(true));
        }
    }

    #[tokio::test]
    async fn a_branch_is_deleted_while_the_projects_checkout_is_detached() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "merged"]);
        git_in(&top, &["checkout", "-q", "--detach"]);
        let git = git_for_tests();

        assert_eq!(
            remove_branch(&git, &removal(&top, "merged", AskedDeletion::Merged)).await,
            BranchOutcome::Deleted
        );
    }

    #[tokio::test]
    async fn the_branch_origin_names_as_its_default_is_never_deleted() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "develop"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/develop", "HEAD"]);
        git_in(
            &top,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/develop",
            ],
        );
        let git = git_for_tests();

        let outcome = remove_branch(&git, &removal(&top, "develop", AskedDeletion::Forced)).await;

        assert_eq!(outcome, BranchOutcome::Kept);
        assert_eq!(has_local_branch(&git, &top, "develop").await, Some(true));
    }

    #[tokio::test]
    async fn no_branch_is_deleted_while_git_cannot_say_which_is_the_default() {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "side"]);
        let unsaid = logging_git(
            scratch.path(),
            "case \"$*\" in *for-each-ref*) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        let outcome = remove_branch(&unsaid, &removal(&top, "main", AskedDeletion::Forced)).await;

        assert_eq!(outcome, BranchOutcome::Kept);
        let git = git_for_tests();
        assert_eq!(has_local_branch(&git, &top, "main").await, Some(true));
    }

    #[tokio::test]
    async fn force_deletion_at_the_refused_tip_deletes_only_a_branch_still_there() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "ahead"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "only here"]);
        git_in(&top, &["checkout", "-q", "main"]);
        let git = git_for_tests();
        let BranchOutcome::NotDeleted { tip: Some(tip), .. } =
            remove_branch(&git, &removal(&top, "ahead", AskedDeletion::Merged)).await
        else {
            panic!("no tip with the refusal");
        };
        git_in(&top, &["checkout", "-q", "ahead"]);
        git_in(
            &top,
            &["commit", "-q", "--allow-empty", "-m", "added meanwhile"],
        );
        git_in(&top, &["checkout", "-q", "main"]);
        let at_tip = removal(&top, "ahead", AskedDeletion::ForcedAt(tip));

        let moved = remove_branch(&git, &at_tip).await;

        assert!(
            matches!(moved, BranchOutcome::NotDeleted { .. }),
            "{moved:?}"
        );
        assert_eq!(has_local_branch(&git, &top, "ahead").await, Some(true));
    }
}
