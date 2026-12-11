//! The branches a worktree is made on and left behind with: the default
//! branch a new one starts at, a start point's full ref, and deletion.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::branch_scan::{LOCAL_PREFIX, REMOTE_PREFIX, branch_refs, scan_branches, scan_refs};
use super::{GitRefusal, lines, output_of, run};
use crate::protocol::SessionExit;

/// How a branch left behind by a removal is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchDeletion {
    /// As `git branch -d`: refused while it holds commits no other branch has.
    Merged,
    /// As `git branch -D`.
    Forced,
}

/// What the New Worktree sheet asks of a project's repository, in one go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWorktreeBranches {
    /// False for an unborn HEAD, where git has nothing to branch from.
    pub has_commits: bool,
    pub local: Vec<String>,
    pub remote: Vec<String>,
    /// The default branch, local before remote; HEAD's own branch, maybe
    /// other work, only where there is none.
    pub suggested_base: String,
}

pub(crate) async fn new_worktree_branches(
    git: &Path,
    project: &Path,
    override_name: Option<&str>,
) -> NewWorktreeBranches {
    let has_commits = run(git, project, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .await
        .is_ok_and(|output| output.succeeded());
    let refs = branch_refs(git, project).await;
    let names = |prefix: &str| -> Vec<String> {
        refs.iter()
            .flatten()
            .filter(|it| it.symref.is_none())
            .filter_map(|it| it.full_name.strip_prefix(prefix))
            .map(str::to_owned)
            .collect()
    };
    let (local, remote) = (names(LOCAL_PREFIX), names(REMOTE_PREFIX));
    let trunk = match &refs {
        Some(refs) => scan_refs(git, project, refs, override_name).await,
        None => None,
    }
    .and_then(|scan| scan.default_branch);
    let suggested = trunk.and_then(|trunk| {
        if local.contains(&trunk.name_without_remote) {
            Some(trunk.name_without_remote)
        } else {
            remote
                .contains(&trunk.short_name)
                .then_some(trunk.short_name)
        }
    });
    let suggested_base = match suggested {
        Some(base) => base,
        None => output_of(git, project, &["rev-parse", "--abbrev-ref", "HEAD"])
            .await
            .ok()
            .and_then(|output| lines(&output.standard_output).into_iter().next())
            .unwrap_or_else(|| "HEAD".to_owned()),
    };
    NewWorktreeBranches {
        has_commits,
        local,
        remote,
        suggested_base,
    }
}

/// The full ref of the project's default branch: the override, else what the
/// clone recorded as origin's, else main or master, a remote's copy first.
pub(crate) async fn default_branch(
    git: &Path,
    project: &Path,
    override_name: Option<&str>,
) -> Option<String> {
    let scan = scan_branches(git, project, override_name).await?;
    scan.default_branch.map(|base| base.full_name)
}

/// The default branch's short name, as a branch of this repository is named.
pub(crate) async fn default_branch_name(git: &Path, project: &Path) -> Option<String> {
    let scan = scan_branches(git, project, None).await?;
    scan.default_branch.map(|base| base.name_without_remote)
}

/// A local branch git would refuse a new `branch` beside: the same name, or one
/// a folder of the other, case folded on macOS. `:short` gives `heads/x` past a tag.
pub(crate) async fn branch_blocking(git: &Path, project: &Path, branch: &str) -> Option<String> {
    let arguments = ["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let spelling = |name: &str| match cfg!(target_os = "macos") {
        true => name.to_lowercase(),
        false => name.to_owned(),
    };
    let wanted = spelling(branch);
    lines(&output.standard_output).into_iter().find(|existing| {
        let held = spelling(existing);
        held == wanted
            || held.starts_with(&format!("{wanted}/"))
            || wanted.starts_with(&format!("{held}/"))
    })
}

pub(crate) async fn branch_tip(git: &Path, project: &Path, branch: &str) -> Option<String> {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    let output = output_of(
        git,
        project,
        &["rev-parse", "--verify", "--quiet", &reference],
    )
    .await
    .ok()?;
    lines(&output.standard_output).into_iter().next()
}

pub(crate) async fn has_local_branch(git: &Path, project: &Path, branch: &str) -> bool {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    run(
        git,
        project,
        &["rev-parse", "--verify", "--quiet", &reference],
    )
    .await
    .is_ok_and(|output| output.succeeded())
}

/// A start point named short, as a local branch, else a remote's, else as
/// typed: a tag named `main` would otherwise win the short form.
pub(crate) async fn start_point_ref(git: &Path, project: &Path, name: &str) -> String {
    for prefix in [LOCAL_PREFIX, REMOTE_PREFIX] {
        let reference = format!("{prefix}{name}");
        let exists = run(
            git,
            project,
            &["show-ref", "--verify", "--quiet", &reference],
        )
        .await
        .is_ok_and(|output| output.succeeded());
        if exists {
            return reference;
        }
    }
    name.to_owned()
}

/// The branch the project's own checkout is on, as a full ref: `Ok(None)`
/// when detached, `Err` when git could not say.
pub(crate) async fn current_branch_ref(
    git: &Path,
    project: &Path,
) -> Result<Option<String>, GitRefusal> {
    let arguments = ["symbolic-ref", "-q", "HEAD"];
    let output = run(git, project, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    // `-q` makes a detached HEAD exit 1 and say nothing.
    if output.exit == SessionExit::Code(1) && output.standard_error.is_empty() {
        return Ok(None);
    }
    if !output.succeeded() {
        return Err(GitRefusal::of(&output, &arguments));
    }
    Ok(lines(&output.standard_output).into_iter().next())
}

pub(crate) async fn delete_branch(
    git: &Path,
    project: &Path,
    branch: &str,
    deletion: BranchDeletion,
) -> Result<(), GitRefusal> {
    let flag = match deletion {
        BranchDeletion::Merged => "-d",
        BranchDeletion::Forced => "-D",
    };
    output_of(git, project, &["branch", flag, "--", branch])
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{
        git_for_tests, git_in, logged_calls, logging_git, repository,
    };

    #[tokio::test]
    async fn a_repository_on_main_has_main_as_its_default_branch() {
        let (_scratch, top) = repository();
        assert_eq!(
            default_branch(&git_for_tests(), &top, None)
                .await
                .as_deref(),
            Some("refs/heads/main")
        );
        assert_eq!(
            default_branch(&git_for_tests(), &top, Some("nope")).await,
            None
        );
    }

    #[tokio::test]
    async fn the_sheet_is_offered_every_branch_and_the_default_one_as_its_base() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "side"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git_in(
            &top,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ],
        );

        let read = new_worktree_branches(&git_for_tests(), &top, None).await;

        assert!(read.has_commits);
        assert_eq!(read.local, ["main", "side"]);
        assert_eq!(read.remote, ["origin/main"]);
        assert_eq!(read.suggested_base, "main");
    }

    #[tokio::test]
    async fn the_sheet_reads_the_branches_in_one_for_each_ref() {
        let (scratch, top) = repository();
        let git = logging_git(scratch.path(), "exec \"$GIT\" \"$@\"");

        let read = new_worktree_branches(&git, &top, None).await;

        assert_eq!(read.suggested_base, "main");
        let calls = logged_calls(scratch.path());
        let reads = calls
            .iter()
            .filter(|it| it.contains("for-each-ref"))
            .count();
        assert_eq!(reads, 1, "{calls:?}");
    }

    #[tokio::test]
    async fn an_unborn_repository_has_no_commits_and_suggests_its_own_head() {
        let scratch = tempfile::tempdir().unwrap();
        git_in(scratch.path(), &["init", "-q", "-b", "trunk"]);

        let read = new_worktree_branches(&git_for_tests(), scratch.path(), None).await;

        assert!(!read.has_commits);
        assert!(read.local.is_empty());
        assert_eq!(read.suggested_base, "HEAD");
    }

    #[tokio::test]
    async fn a_short_start_point_names_the_local_branch_before_a_tag() {
        let (_scratch, top) = repository();
        git_in(&top, &["tag", "main"]);
        let git = git_for_tests();

        assert_eq!(start_point_ref(&git, &top, "main").await, "refs/heads/main");
        assert_eq!(start_point_ref(&git, &top, "v1").await, "v1");
    }

    #[tokio::test]
    async fn an_unmerged_branch_is_kept_by_a_safe_deletion_and_taken_by_a_forced_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "side"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "only here"]);
        git_in(&top, &["checkout", "-q", "main"]);
        let git = git_for_tests();

        let refusal = delete_branch(&git, &top, "side", BranchDeletion::Merged).await;
        assert!(refusal.unwrap_err().0.contains("not fully merged"));
        assert!(has_local_branch(&git, &top, "side").await);
        delete_branch(&git, &top, "side", BranchDeletion::Forced)
            .await
            .unwrap();
        assert!(!has_local_branch(&git, &top, "side").await);
        assert_eq!(
            current_branch_ref(&git, &top).await,
            Ok(Some("refs/heads/main".to_owned()))
        );
    }

    #[tokio::test]
    async fn a_branch_the_name_is_or_would_nest_with_blocks_a_new_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "feat"]);
        let git = git_for_tests();

        assert_eq!(
            branch_blocking(&git, &top, "feat").await,
            Some("feat".to_owned())
        );
        assert_eq!(
            branch_blocking(&git, &top, "feat/tabs").await,
            Some("feat".to_owned())
        );
        assert_eq!(branch_blocking(&git, &top, "fea").await, None);
        assert_eq!(branch_blocking(&git, &top, "feature").await, None);
    }

    #[tokio::test]
    async fn a_branch_sharing_its_name_with_a_tag_still_blocks_a_new_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "release"]);
        git_in(&top, &["tag", "release"]);

        assert_eq!(
            branch_blocking(&git_for_tests(), &top, "release").await,
            Some("release".to_owned())
        );
    }
}
