//! The branches a worktree is made on and left behind with: the default
//! branch a new one starts at, a start point's full ref, and deletion.

use std::path::Path;

use multishell_core::shared::text::case_folded;
use serde::{Deserialize, Serialize};

use super::blocking_work::on_blocking_thread;
use super::branch_scan::{DefaultBranch, branch_refs, scan_branches, scan_refs};
use super::common_directory::{common_git_directory, is_case_blind};
use super::head::{head_commit, object_id};
use super::output_text::first_line;
use super::ref_names::{LOCAL_PREFIX, REMOTE_PREFIX, local_branch_ref};
use super::{GitRefusal, lines, output_of, run};

/// How a branch left behind by a removal is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchDeletion {
    /// As `git branch -d`: refused unless its upstream, or `HEAD` where it has
    /// none, holds its commits.
    Merged,
    /// As `git branch -D`.
    Forced,
}

/// What the New Worktree sheet asks of a project's repository, in one go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWorktreeBranches {
    /// False only where git says HEAD is unborn, so has nothing to branch from.
    pub has_commits: bool,
    /// False where git could not list the branches, which leaves both lists empty.
    pub is_list_read: bool,
    pub local: Vec<String>,
    pub remote: Vec<String>,
    /// The default branch, local before remote; HEAD's own branch, maybe
    /// other work, only where there is none.
    pub suggested_base: String,
    /// Named short as the merge badge measures it, a remote's copy first.
    pub default_branch: Option<String>,
}

impl NewWorktreeBranches {
    /// A list git could not read says nothing of the default branch `scanned` earlier.
    #[must_use]
    pub fn or_from_scan(mut self, scanned: Option<&DefaultBranch>) -> NewWorktreeBranches {
        if let Some(scanned) = scanned.filter(|_| !self.is_list_read) {
            self.suggested_base.clone_from(&scanned.short_name);
            self.default_branch = Some(scanned.short_name.clone());
        }
        self
    }
}

pub async fn new_worktree_branches(
    git: &Path,
    project: &Path,
    override_name: Option<&str>,
) -> NewWorktreeBranches {
    let has_commits = !matches!(head_commit(git, project).await, Ok(None));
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
    let suggested = trunk.as_ref().and_then(|trunk| {
        if local.contains(&trunk.name_without_remote) {
            Some(trunk.name_without_remote.clone())
        } else {
            remote
                .contains(&trunk.short_name)
                .then(|| trunk.short_name.clone())
        }
    });
    let suggested_base = match suggested {
        Some(base) => base,
        None => output_of(git, project, &["rev-parse", "--abbrev-ref", "HEAD"])
            .await
            .ok()
            .and_then(|output| first_line(&output.standard_output))
            .unwrap_or_else(|| "HEAD".to_owned()),
    };
    NewWorktreeBranches {
        has_commits,
        is_list_read: refs.is_some(),
        local,
        remote,
        suggested_base,
        default_branch: trunk.map(|trunk| trunk.short_name),
    }
}

/// The default branch's short name, as a branch of this repository is named.
/// `None` where git could not say too.
pub async fn default_branch_name(git: &Path, project: &Path) -> Option<String> {
    let scan = scan_branches(git, project, None).await?;
    scan.default_branch.map(|base| base.name_without_remote)
}

/// A local branch git would refuse a new `branch` beside: the same name, or one
/// a folder of the other. `:short` gives `heads/x` past a tag.
pub async fn branch_blocking(git: &Path, project: &Path, branch: &str) -> Option<String> {
    let arguments = ["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let folds_case = folds_branch_names(git, project).await;
    let spelling = |name: &str| match folds_case {
        true => case_folded(name).collect(),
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

/// Loose ref files on a case-blind disk: `Taken` is the file `taken` already is.
async fn folds_branch_names(git: &Path, project: &Path) -> bool {
    let common = common_git_directory(git, project).await;
    let project = project.to_path_buf();
    on_blocking_thread(move || match common {
        Ok(common) => is_case_blind(&common) && !common.join("reftable").exists(),
        Err(_) => is_case_blind(&project),
    })
    .await
    .unwrap_or(cfg!(target_os = "macos"))
}

pub async fn branch_tip(git: &Path, project: &Path, branch: &str) -> Option<String> {
    object_id(git, project, &local_branch_ref(branch))
        .await
        .ok()
        .flatten()
}

/// `None` where git failed, which says nothing of the branch.
pub async fn has_local_branch(git: &Path, project: &Path, branch: &str) -> Option<bool> {
    let tip = object_id(git, project, &local_branch_ref(branch))
        .await
        .ok()?;
    Some(tip.is_some())
}

/// A start point named short, as a local branch, else a remote's, else as
/// typed: a tag named `main` would otherwise win the short form.
pub async fn start_point_ref(git: &Path, project: &Path, name: &str) -> String {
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

pub async fn delete_branch(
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
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::current_branch_ref;
    use crate::test_repository::{
        git_failing_at, git_for_tests, git_in, is_on_case_blind_disk, logged_calls, logging_git,
        repository, try_git,
    };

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
        assert_eq!(read.default_branch.as_deref(), Some("origin/main"));
    }

    #[tokio::test]
    async fn the_sheet_reads_the_branches_in_one_for_each_ref() {
        let (scratch, top) = repository();
        let git = logging_git(scratch.path());

        let read = new_worktree_branches(&git, &top, None).await;

        assert_eq!(read.suggested_base, "main");
        let calls = logged_calls(scratch.path());
        let reads = calls
            .iter()
            .filter(|it| it.contains("for-each-ref"))
            .count();
        assert_eq!(reads, 1, "{calls:?}");
    }

    #[test]
    fn only_a_list_git_could_not_read_falls_back_on_the_branch_scanned_before() {
        let scanned = DefaultBranch {
            short_name: "origin/main".to_owned(),
            name_without_remote: "main".to_owned(),
            tip: "a1b2".to_owned(),
            full_name: "refs/remotes/origin/main".to_owned(),
        };
        let read = |is_list_read| NewWorktreeBranches {
            has_commits: true,
            is_list_read,
            suggested_base: "other".to_owned(),
            ..NewWorktreeBranches::default()
        };

        let fallen_back = read(false).or_from_scan(Some(&scanned));

        assert_eq!(fallen_back.suggested_base, "origin/main");
        assert_eq!(fallen_back.default_branch.as_deref(), Some("origin/main"));
        assert_eq!(read(true).or_from_scan(Some(&scanned)), read(true));
        assert_eq!(read(false).or_from_scan(None), read(false));
    }

    #[tokio::test]
    async fn an_unborn_repository_has_no_commits_and_suggests_its_own_head() {
        let scratch = scratch_dir("branches");
        git_in(scratch.path(), &["init", "-q", "-b", "trunk"]);

        let read = new_worktree_branches(&git_for_tests(), scratch.path(), None).await;

        assert!(!read.has_commits);
        assert!(read.local.is_empty());
        assert_eq!(read.suggested_base, "HEAD");
        assert_eq!(read.default_branch, None);
    }

    #[tokio::test]
    async fn only_a_head_git_says_is_unborn_has_no_commits() {
        let (scratch, top) = repository();
        let git = git_failing_at(scratch.path(), "*'--quiet HEAD'");

        assert!(new_worktree_branches(&git, &top, None).await.has_commits);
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
        assert!(
            refusal
                .unwrap_err()
                .to_string()
                .contains("not fully merged")
        );
        assert_eq!(has_local_branch(&git, &top, "side").await, Some(true));
        delete_branch(&git, &top, "side", BranchDeletion::Forced)
            .await
            .unwrap();
        assert_eq!(has_local_branch(&git, &top, "side").await, Some(false));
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
    async fn a_name_only_a_case_blind_disk_folds_onto_a_branch_is_blocked_there_alone() {
        let (scratch, top) = repository();
        git_in(&top, &["branch", "straße"]);
        let is_blind = is_on_case_blind_disk(scratch.path());
        let git = git_for_tests();

        for wanted in ["STRASSE", "Straße/tabs"] {
            assert_eq!(
                branch_blocking(&git, &top, wanted).await,
                is_blind.then(|| "straße".to_owned()),
                "{wanted}"
            );
        }
    }

    #[tokio::test]
    async fn a_bare_reftable_repository_keeps_branch_names_apart_by_case() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "feat"]);
        let bare = top.with_file_name("bare.git");
        let folder = bare.to_str().unwrap();
        try_git(
            &top,
            &[
                "clone",
                "-q",
                "--bare",
                "--ref-format=reftable",
                ".",
                folder,
            ],
        );
        // Debian bookworm's git 2.39 predates reftable; there is nothing to check.
        if !bare.join("reftable").exists() {
            return;
        }
        let git = git_for_tests();

        assert_eq!(branch_blocking(&git, &bare, "Feat").await, None);
        assert_eq!(
            branch_blocking(&git, &bare, "feat").await,
            Some("feat".to_owned())
        );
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
