//! Whether a branch has a change its merged pull request's head lacks.
//! See Docs/design/services/branch-matching.md.

use std::collections::HashSet;
use std::path::Path;

use super::{lines, output_of};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ChangesPastHead {
    pub(crate) head: String,
    pub(crate) tip: String,
    /// `origin/feat`: commits only it holds are still the branch's, where
    /// another remote branch's came with a sync.
    pub(crate) own_remote_branch: String,
    /// The local branch, left out of the other branches likewise.
    pub(crate) own_branch: String,
}

/// `None` where git could not say, as for a head this clone lacks.
pub(crate) async fn has_changes_past_head(
    git: &Path,
    project: &Path,
    asked: &ChangesPastHead,
) -> Option<bool> {
    let ChangesPastHead { head, tip, .. } = asked;
    let own_remote_branch = format!("--exclude={}", asked.own_remote_branch);
    let own_branch = format!("--exclude={}", asked.own_branch);
    // A sync's merge commit is no change `git cherry` would weigh.
    let unpublished = [
        "rev-list",
        "--no-merges",
        tip,
        "--not",
        head,
        &own_remote_branch,
        "--remotes",
        &own_branch,
        "--branches",
    ];
    let own_commits = output_of(git, project, &unpublished).await.ok()?;
    let own_commits: HashSet<String> = lines(&own_commits.standard_output).into_iter().collect();
    // Patching is the dear half, and a branch with no commit of its own needs none.
    if own_commits.is_empty() {
        return Some(false);
    }
    let compared = output_of(git, project, &["cherry", head, tip]).await.ok()?;
    let is_own_change = |line: &String| {
        line.strip_prefix("+ ")
            .is_some_and(|commit| own_commits.contains(commit.trim()))
    };
    Some(lines(&compared.standard_output).iter().any(is_own_change))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::super::test_repository::{git_for_tests, git_in, repository};
    use super::*;

    /// `feat` with one commit, merged as it then stood.
    struct MergedBranch {
        _scratch: TempDir,
        top: PathBuf,
        head: String,
    }

    impl MergedBranch {
        fn new() -> MergedBranch {
            let (scratch, top) = repository();
            git_in(&top, &["checkout", "-q", "-b", "feat"]);
            let mut merged = MergedBranch {
                _scratch: scratch,
                top,
                head: String::new(),
            };
            merged.head = merged.commit("one");
            merged
        }

        fn commit(&self, file: &str) -> String {
            std::fs::write(self.top.join(file), file).unwrap();
            git_in(&self.top, &["add", file]);
            git_in(&self.top, &["commit", "-q", "-m", file]);
            git_in(&self.top, &["rev-parse", "HEAD"])
        }

        async fn has_changes(&self) -> Option<bool> {
            let asked = ChangesPastHead {
                head: self.head.clone(),
                tip: git_in(&self.top, &["rev-parse", "feat"]),
                own_remote_branch: "origin/feat".to_owned(),
                own_branch: "feat".to_owned(),
            };
            has_changes_past_head(&git_for_tests(), &self.top, &asked).await
        }
    }

    #[tokio::test]
    async fn a_commit_after_the_merge_is_a_change_though_its_own_remote_branch_has_it() {
        let merged = MergedBranch::new();
        assert_eq!(merged.has_changes().await, Some(false));

        merged.commit("two");
        git_in(
            &merged.top,
            &["update-ref", "refs/remotes/origin/feat", "feat"],
        );

        assert_eq!(merged.has_changes().await, Some(true));
    }

    #[tokio::test]
    async fn a_sync_from_another_branch_and_a_rebase_of_the_same_patch_are_no_change() {
        let merged = MergedBranch::new();
        let trunk = git_in(&merged.top, &["rev-parse", "HEAD~1"]);
        git_in(&merged.top, &["checkout", "-q", "-b", "trunk", &trunk]);
        merged.commit("landed");
        git_in(&merged.top, &["checkout", "-q", "feat"]);

        git_in(&merged.top, &["merge", "-q", "--no-edit", "trunk"]);
        assert_eq!(merged.has_changes().await, Some(false));

        git_in(&merged.top, &["reset", "-q", "--hard", &merged.head]);
        git_in(&merged.top, &["rebase", "-q", "trunk"]);
        assert_ne!(git_in(&merged.top, &["rev-parse", "feat"]), merged.head);
        assert_eq!(merged.has_changes().await, Some(false));
    }

    #[tokio::test]
    async fn a_head_this_clone_lacks_gets_no_answer() {
        let mut merged = MergedBranch::new();
        merged.head = "0123456789".repeat(4);

        assert_eq!(merged.has_changes().await, None);
    }
}
