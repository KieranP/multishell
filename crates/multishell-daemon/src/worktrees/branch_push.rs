//! What a new pull request needs pushed first, asked of git and the remote as
//! they stand now. See docs/design/services/create-and-merge.md.

use std::path::{Path, PathBuf};

use multishell_git::{
    BranchUpstream, GitRemote, USUAL_REMOTE, commits_past, configured_push_remote,
    remote_has_branch, remotes,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchPushCheck {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    pub branch: String,
    /// Where the last scan found it published.
    pub upstream: Option<BranchUpstream>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckedBranchPush {
    /// The remote holds every commit, under this name.
    NothingToPush {
        remote: String,
        remote_branch: String,
    },
    Needed {
        remote: String,
        remote_branch: String,
        reason: PushReason,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PushReason {
    /// The remote has no branch of that name.
    NewBranch,
    /// It has one, which this branch does not track.
    UntrackedBranch,
    UnpushedCommits(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchPushRefusal {
    NoRemote,
    /// git did not list them, or say which one config names for pushes.
    RemotesUnknown,
    /// git did not count them.
    UnpushedCommitsUnknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchPush {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    pub branch: String,
    pub remote: String,
    pub remote_branch: String,
}

pub(crate) async fn check_branch_push(
    git: &Path,
    check: &BranchPushCheck,
) -> Result<CheckedBranchPush, BranchPushRefusal> {
    let (folder, branch) = (check.worktree.as_path(), check.branch.as_str());
    let mut published = check.upstream.clone();
    // The scan's tip is as of the last fetch; the remote may have deleted it since.
    if let Some(upstream) = &mut published
        && upstream.tip.is_some()
        && remote_has_branch(git, folder, &upstream.remote, &upstream.branch).await == Some(false)
    {
        upstream.tip = None;
    }
    let mut unpushed = None;
    if let Some(upstream) = &published
        && let Some(tip) = &upstream.tip
    {
        let count = commits_past(git, folder, branch, tip)
            .await
            .ok_or(BranchPushRefusal::UnpushedCommitsUnknown)?;
        if count == 0 {
            return Ok(CheckedBranchPush::NothingToPush {
                remote: upstream.remote.clone(),
                remote_branch: upstream.branch.clone(),
            });
        }
        unpushed = Some(count);
    }
    let remotes = remotes(git, folder).await;
    let push_remote = configured_push_remote(git, folder, branch)
        .await
        .map_err(|_| BranchPushRefusal::RemotesUnknown)?;
    if let Some(upstream) = published
        && !pushes_elsewhere(&upstream.remote, push_remote.as_deref(), remotes.as_deref())
    {
        return Ok(CheckedBranchPush::Needed {
            remote: upstream.remote,
            remote_branch: upstream.branch,
            reason: unpushed.map_or(PushReason::NewBranch, PushReason::UnpushedCommits),
        });
    }
    let remotes = remotes.ok_or(BranchPushRefusal::RemotesUnknown)?;
    let remote = remote_for_new_branch(&remotes, push_remote.as_deref())
        .ok_or(BranchPushRefusal::NoRemote)?;
    let reason = match remote_has_branch(git, folder, remote, branch).await {
        Some(true) => PushReason::UntrackedBranch,
        Some(false) | None => PushReason::NewBranch,
    };
    Ok(CheckedBranchPush::Needed {
        remote: remote.to_owned(),
        remote_branch: branch.to_owned(),
        reason,
    })
}

/// Whether config names a remote for pushes that is not the one followed. It
/// lacks the branch, or the scan would have found it there.
fn pushes_elsewhere(
    followed: &str,
    push_remote: Option<&str>,
    remotes: Option<&[GitRemote]>,
) -> bool {
    push_remote.is_some_and(|named| {
        named != followed && remotes.is_none_or(|remotes| remotes.iter().any(|it| it.name == named))
    })
}

fn remote_for_new_branch<'a>(
    remotes: &'a [GitRemote],
    push_remote: Option<&str>,
) -> Option<&'a str> {
    let named = |name: &str| remotes.iter().find(|it| it.name == name);
    push_remote
        .and_then(named)
        .or_else(|| named(USUAL_REMOTE))
        .or_else(|| remotes.first())
        .map(|it| it.name.as_str())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use multishell_git::test_repository::{
        add_remote, git_for_tests, git_in, logging_git, repository,
    };
    use multishell_git::{branch_refs, published_branches};
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    /// On `feat`, with an `origin` that has only what each test pushes.
    fn on_feat() -> (tempfile::TempDir, PathBuf) {
        let (scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        (scratch, top)
    }

    fn commit(top: &Path) {
        git_in(top, &["commit", "-q", "--allow-empty", "-m", "more"]);
    }

    async fn scanned_upstream(top: &Path) -> Option<BranchUpstream> {
        let refs = branch_refs(&git_for_tests(), top).await.unwrap();
        let feat = HashSet::from(["feat".to_owned()]);
        let scanned = published_branches(&refs, &feat).remove("feat")?;
        scanned.untracked_own_name.or(scanned.followed)
    }

    async fn checked_with(
        git: &Path,
        top: &Path,
        upstream: Option<BranchUpstream>,
    ) -> Result<CheckedBranchPush, BranchPushRefusal> {
        let check = BranchPushCheck {
            worktree: top.to_path_buf(),
            branch: "feat".to_owned(),
            upstream,
        };
        check_branch_push(git, &check).await
    }

    async fn checked(top: &Path) -> Result<CheckedBranchPush, BranchPushRefusal> {
        checked_with(&git_for_tests(), top, scanned_upstream(top).await).await
    }

    fn needed(
        remote: &str,
        remote_branch: &str,
        reason: PushReason,
    ) -> Result<CheckedBranchPush, BranchPushRefusal> {
        Ok(CheckedBranchPush::Needed {
            remote: remote.to_owned(),
            remote_branch: remote_branch.to_owned(),
            reason,
        })
    }

    #[tokio::test]
    async fn a_branch_nobody_pushed_is_new_to_origin_unless_it_names_a_remote_for_pushes() {
        let (_scratch, top) = on_feat();
        add_remote(&top, "fork");
        let to_origin = checked(&top).await;
        git_in(&top, &["config", "branch.feat.pushRemote", "fork"]);

        assert_eq!(to_origin, needed("origin", "feat", PushReason::NewBranch));
        assert_eq!(
            checked(&top).await,
            needed("fork", "feat", PushReason::NewBranch)
        );
    }

    #[tokio::test]
    async fn a_branch_the_remote_has_under_its_name_untracked_is_not_called_new() {
        let (_scratch, top) = on_feat();
        git_in(&top, &["push", "-q", "origin", "feat"]);
        git_in(&top, &["update-ref", "-d", "refs/remotes/origin/feat"]);

        assert_eq!(
            checked(&top).await,
            needed("origin", "feat", PushReason::UntrackedBranch)
        );
    }

    #[tokio::test]
    async fn a_published_branch_needs_a_push_only_for_the_commits_its_remote_lacks() {
        let (_scratch, top) = on_feat();
        git_in(&top, &["push", "-q", "-u", "origin", "feat:kp/feat"]);
        let pushed = checked(&top).await;
        commit(&top);

        assert_eq!(
            pushed,
            Ok(CheckedBranchPush::NothingToPush {
                remote: "origin".to_owned(),
                remote_branch: "kp/feat".to_owned(),
            })
        );
        assert_eq!(
            checked(&top).await,
            needed("origin", "kp/feat", PushReason::UnpushedCommits(1))
        );
    }

    #[tokio::test]
    async fn a_branch_the_remote_deleted_since_the_last_fetch_is_new_again() {
        let (_scratch, top) = on_feat();
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        let upstream = scanned_upstream(&top).await;
        git_in(&top, &["push", "-q", "origin", "--delete", "feat"]);

        assert!(upstream.as_ref().unwrap().tip.is_some());
        assert_eq!(
            checked_with(&git_for_tests(), &top, upstream).await,
            needed("origin", "feat", PushReason::NewBranch)
        );
    }

    #[tokio::test]
    async fn a_branch_following_one_remote_goes_to_the_fork_config_names_if_there_is_one() {
        let (_scratch, top) = on_feat();
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        commit(&top);
        git_in(&top, &["config", "remote.pushDefault", "fork"]);
        let with_no_such_remote = checked(&top).await;
        add_remote(&top, "fork");

        assert_eq!(
            with_no_such_remote,
            needed("origin", "feat", PushReason::UnpushedCommits(1))
        );
        assert_eq!(
            checked(&top).await,
            needed("fork", "feat", PushReason::NewBranch)
        );
    }

    #[tokio::test]
    async fn no_remote_is_told_apart_from_remotes_git_did_not_list() {
        let (_scratch, top) = repository();
        let elsewhere = scratch_dir("branch-push");
        let unlisted = logging_git(
            elsewhere.path(),
            "case \"$*\" in *'remote -v'*) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        assert_eq!(checked(&top).await, Err(BranchPushRefusal::NoRemote));
        assert_eq!(
            checked_with(&unlisted, &top, None).await,
            Err(BranchPushRefusal::RemotesUnknown)
        );
    }

    #[tokio::test]
    async fn a_remote_for_pushes_git_could_not_read_is_not_taken_for_none() {
        let (scratch, top) = on_feat();
        add_remote(&top, "fork");
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        commit(&top);
        git_in(&top, &["config", "branch.feat.pushRemote", "fork"]);
        let unread = logging_git(
            scratch.path(),
            "case \"$*\" in *pushRemote*) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        for upstream in [None, scanned_upstream(&top).await] {
            assert_eq!(
                checked_with(&unread, &top, upstream).await,
                Err(BranchPushRefusal::RemotesUnknown)
            );
        }
    }

    #[tokio::test]
    async fn commits_git_could_not_count_are_not_taken_for_none() {
        let (_scratch, top) = on_feat();
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        let upstream = BranchUpstream {
            remote: "origin".to_owned(),
            branch: "feat".to_owned(),
            tip: Some("f".repeat(40)),
        };

        assert_eq!(
            checked_with(&git_for_tests(), &top, Some(upstream)).await,
            Err(BranchPushRefusal::UnpushedCommitsUnknown)
        );
    }
}
