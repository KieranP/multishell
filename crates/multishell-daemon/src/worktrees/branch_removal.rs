//! A removed worktree's branch, deleted last, after the post-delete hook, so a
//! hook that pushes it still finds it; see Docs/design/worktrees/creating-and-removing.md.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{
    BranchDeletion, branch_tip, current_branch_ref, default_branch_name, delete_branch,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchRemoval {
    #[serde(with = "crate::protocol::wire_path")]
    pub project: PathBuf,
    pub branch: String,
    pub deletion: BranchDeletion,
    /// A forced deletion only while the branch is still at this commit, the one a
    /// refusal showed or a pull request merged; moved since, `-d` judges it.
    #[serde(default)]
    pub force_only_at_tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchOutcome {
    Kept,
    Deleted,
    /// git refused, in its words, with the commit the branch was at.
    NotDeleted {
        said: String,
        tip: Option<String>,
    },
}

/// The default branch and the one the project's own checkout is on are
/// never deleted, and a failed read of the checkout's deletes nothing.
pub(crate) async fn remove_branch(git: &Path, removal: &BranchRemoval) -> BranchOutcome {
    let own_ref = format!("refs/heads/{}", removal.branch);
    match current_branch_ref(git, &removal.project).await {
        Ok(current) if current.as_deref() != Some(own_ref.as_str()) => {}
        _ => return BranchOutcome::Kept,
    }
    if default_branch_name(git, &removal.project).await.as_deref() == Some(&removal.branch) {
        return BranchOutcome::Kept;
    }
    let deletion = match &removal.force_only_at_tip {
        Some(tip)
            if branch_tip(git, &removal.project, &removal.branch)
                .await
                .as_ref()
                != Some(tip) =>
        {
            BranchDeletion::Merged
        }
        _ => removal.deletion,
    };
    match delete_branch(git, &removal.project, &removal.branch, deletion).await {
        Ok(()) => BranchOutcome::Deleted,
        Err(refusal) => BranchOutcome::NotDeleted {
            said: refusal.0,
            tip: branch_tip(git, &removal.project, &removal.branch).await,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::has_local_branch;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn removal(top: &Path, branch: &str, deletion: BranchDeletion) -> BranchRemoval {
        BranchRemoval {
            project: top.to_path_buf(),
            branch: branch.to_owned(),
            deletion,
            force_only_at_tip: None,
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

        let deleted = remove_branch(&git, &removal(&top, "merged", BranchDeletion::Merged)).await;
        let kept = remove_branch(&git, &removal(&top, "ahead", BranchDeletion::Merged)).await;

        assert_eq!(deleted, BranchOutcome::Deleted);
        assert!(
            matches!(kept, BranchOutcome::NotDeleted { said, .. } if said.contains("not fully merged"))
        );
        assert_eq!(has_local_branch(&git, &top, "ahead").await, Some(true));
        assert_eq!(
            remove_branch(&git, &removal(&top, "ahead", BranchDeletion::Forced)).await,
            BranchOutcome::Deleted
        );
    }

    #[tokio::test]
    async fn the_branch_the_projects_checkout_is_on_is_never_deleted() {
        let (_scratch, top) = repository();
        let git = git_for_tests();

        assert_eq!(
            remove_branch(&git, &removal(&top, "main", BranchDeletion::Forced)).await,
            BranchOutcome::Kept
        );
        assert_eq!(has_local_branch(&git, &top, "main").await, Some(true));
    }

    #[tokio::test]
    async fn a_branch_is_deleted_while_the_projects_checkout_is_detached() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "merged"]);
        git_in(&top, &["checkout", "-q", "--detach"]);
        let git = git_for_tests();

        assert_eq!(
            remove_branch(&git, &removal(&top, "merged", BranchDeletion::Merged)).await,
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

        let outcome = remove_branch(&git, &removal(&top, "develop", BranchDeletion::Forced)).await;

        assert_eq!(outcome, BranchOutcome::Kept);
        assert_eq!(has_local_branch(&git, &top, "develop").await, Some(true));
    }

    #[tokio::test]
    async fn force_deletion_at_the_refused_tip_deletes_only_a_branch_still_there() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "ahead"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "only here"]);
        git_in(&top, &["checkout", "-q", "main"]);
        let git = git_for_tests();
        let BranchOutcome::NotDeleted { tip: Some(tip), .. } =
            remove_branch(&git, &removal(&top, "ahead", BranchDeletion::Merged)).await
        else {
            panic!("no tip with the refusal");
        };
        git_in(&top, &["checkout", "-q", "ahead"]);
        git_in(
            &top,
            &["commit", "-q", "--allow-empty", "-m", "added meanwhile"],
        );
        git_in(&top, &["checkout", "-q", "main"]);
        let at_tip = BranchRemoval {
            force_only_at_tip: Some(tip),
            ..removal(&top, "ahead", BranchDeletion::Forced)
        };

        let moved = remove_branch(&git, &at_tip).await;

        assert!(
            matches!(moved, BranchOutcome::NotDeleted { .. }),
            "{moved:?}"
        );
        assert_eq!(has_local_branch(&git, &top, "ahead").await, Some(true));
    }
}
