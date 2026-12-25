//! Where each branch is published on a remote: what its pull request and runs
//! are filed under. See docs/design/services/branch-matching.md.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::branch_scan::BranchRef;
use super::ref_names::{LOCAL_PREFIX, REMOTE_PREFIX, short_local_branch};
use super::remotes::USUAL_REMOTE;

/// The repository itself, as a branch tracking a local one names its remote.
pub(crate) const THIS_REPOSITORY: &str = ".";

/// The remote branch a local branch is published at, by the names the remote
/// knows it by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchUpstream {
    pub remote: String,
    /// On the remote, which need not be the local name.
    pub branch: String,
    /// Where the remote-tracking ref points; `None` where it has gone.
    pub tip: Option<String>,
}

impl BranchUpstream {
    /// `origin/feat`.
    pub fn remote_tracking_name(&self) -> String {
        format!("{}/{}", self.remote, self.branch)
    }
}

/// What one scan says of where a branch is published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedBranch {
    pub tip: String,
    /// Its own name on the remote, untracked. It comes before `followed`, but
    /// counts only once the branch held its tip.
    pub untracked_own_name: Option<BranchUpstream>,
    pub followed: Option<BranchUpstream>,
}

/// By the local branch.
pub type PublishedBranches = HashMap<String, PublishedBranch>;

/// Where each of `branches` that `refs` holds is published.
pub fn published_branches(refs: &[BranchRef], branches: &HashSet<String>) -> PublishedBranches {
    let mut tips: HashMap<&str, &str> = HashMap::new();
    for reference in refs {
        tips.entry(&reference.full_name).or_insert(&reference.tip);
    }
    let mut published = PublishedBranches::new();
    for reference in refs {
        let Some(name) = reference.full_name.strip_prefix(LOCAL_PREFIX) else {
            continue;
        };
        if branches.contains(name) {
            published
                .entry(name.to_owned())
                .or_insert_with(|| PublishedBranch {
                    tip: reference.tip.clone(),
                    untracked_own_name: untracked_own_name(reference, name, &tips),
                    followed: followed_branch(reference, name, &tips),
                });
        }
    }
    published
}

/// Its own name on the remote its pushes go to, where that is not the branch
/// git tracks for it: a push without `-u`, or a stale same-named one.
fn untracked_own_name(
    reference: &BranchRef,
    name: &str,
    tips: &HashMap<&str, &str>,
) -> Option<BranchUpstream> {
    let pushed_to = push_remote(reference);
    if Some(pushed_to) == followed_remote(reference) && followed_name(reference) == Some(name) {
        return None;
    }
    let tip = tips.get(format!("{REMOTE_PREFIX}{pushed_to}/{name}").as_str())?;
    Some(BranchUpstream {
        remote: pushed_to.to_owned(),
        branch: name.to_owned(),
        tip: Some((*tip).to_owned()),
    })
}

/// Its own name followed elsewhere was pushed there; another name, pushed to
/// another remote, is someone else's branch it was cut from.
fn followed_branch(
    reference: &BranchRef,
    name: &str,
    tips: &HashMap<&str, &str>,
) -> Option<BranchUpstream> {
    let remote = followed_remote(reference)?;
    let branch = followed_name(reference)?;
    if push_remote(reference) != remote && branch != name {
        return None;
    }
    let tracking_ref = reference.upstream.tracking_ref.as_deref();
    Some(BranchUpstream {
        remote: remote.to_owned(),
        branch: branch.to_owned(),
        tip: tracking_ref
            .and_then(|it| tips.get(it))
            .map(|tip| (*tip).to_owned()),
    })
}

fn followed_remote(reference: &BranchRef) -> Option<&str> {
    let remote = reference.upstream.remote.as_deref()?;
    (remote != THIS_REPOSITORY).then_some(remote)
}

fn followed_name(reference: &BranchRef) -> Option<&str> {
    reference
        .upstream
        .remote_ref
        .as_deref()
        .map(short_local_branch)
}

fn push_remote(reference: &BranchRef) -> &str {
    reference
        .push_remote
        .as_deref()
        .filter(|it| *it != THIS_REPOSITORY)
        .or_else(|| followed_remote(reference))
        .unwrap_or(USUAL_REMOTE)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::branch_scan::branch_refs;
    use crate::test_repository::{add_remote, git_for_tests, git_in, repository};

    async fn published(top: &Path, branch: &str) -> PublishedBranch {
        let refs = branch_refs(&git_for_tests(), top).await.unwrap();
        let mut published = published_branches(&refs, &HashSet::from([branch.to_owned()]));
        let found = published.remove(branch).unwrap();
        assert!(published.is_empty(), "{published:?}");
        found
    }

    fn upstream(remote: &str, branch: &str, tip: &str) -> BranchUpstream {
        BranchUpstream {
            remote: remote.to_owned(),
            branch: branch.to_owned(),
            tip: Some(tip.to_owned()),
        }
    }

    #[tokio::test]
    async fn a_branch_beside_a_remote_branch_of_its_name_falls_back_on_what_it_follows() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["push", "-q", "-u", "origin", "main"]);
        git_in(&top, &["push", "-q", "origin", "main:feat", "main:alone"]);
        git_in(&top, &["branch", "-q", "--track", "feat", "origin/main"]);
        git_in(&top, &["branch", "-q", "--no-track", "alone", "main"]);
        let tip = git_in(&top, &["rev-parse", "main"]);

        let feat = published(&top, "feat").await;
        let alone = published(&top, "alone").await;

        assert_eq!(
            feat.untracked_own_name,
            Some(upstream("origin", "feat", &tip))
        );
        assert_eq!(feat.followed, Some(upstream("origin", "main", &tip)));
        assert_eq!(
            alone.untracked_own_name,
            Some(upstream("origin", "alone", &tip))
        );
        assert_eq!(alone.followed, None);
    }

    #[tokio::test]
    async fn a_branch_tracking_its_own_name_has_nothing_to_fall_back_on_though_it_is_gone() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);

        let tracked = published(&top, "feat").await;
        git_in(&top, &["update-ref", "-d", "refs/remotes/origin/feat"]);
        let gone = published(&top, "feat").await;

        let followed = tracked.followed.unwrap();
        assert_eq!(followed.branch, "feat");
        assert!(followed.tip.is_some());
        assert_eq!(tracked.untracked_own_name, None);
        assert_eq!(gone.untracked_own_name, None);
        assert_eq!(gone.followed.unwrap().tip, None);
    }

    #[tokio::test]
    async fn a_branch_pushing_to_a_fork_of_its_name_falls_back_on_the_branch_it_tracks() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        add_remote(&top, "fork");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        git_in(&top, &["push", "-q", "fork", "feat"]);
        git_in(&top, &["config", "branch.feat.pushRemote", "fork"]);
        let tip = git_in(&top, &["rev-parse", "feat"]);

        let scanned = published(&top, "feat").await;

        assert_eq!(
            scanned.untracked_own_name,
            Some(upstream("fork", "feat", &tip))
        );
        assert_eq!(scanned.followed, Some(upstream("origin", "feat", &tip)));
    }

    #[tokio::test]
    async fn a_branch_is_published_where_it_was_pushed_under_another_name_or_lacking_on_the_fork() {
        for (pushed_as, pushes_to_a_fork) in [("shared/feat", false), ("feat", true)] {
            let (_scratch, top) = repository();
            add_remote(&top, "origin");
            add_remote(&top, "fork");
            git_in(&top, &["branch", "-q", "feat"]);
            let pushed = format!("feat:{pushed_as}");
            git_in(&top, &["push", "-q", "-u", "origin", &pushed]);
            if pushes_to_a_fork {
                git_in(&top, &["config", "remote.pushDefault", "fork"]);
            }
            let tip = git_in(&top, &["rev-parse", "feat"]);

            let scanned = published(&top, "feat").await;

            let expected = upstream("origin", pushed_as, &tip);
            assert_eq!(scanned.untracked_own_name, None);
            assert_eq!(scanned.followed, Some(expected));
        }
    }

    #[tokio::test]
    async fn a_branch_tracking_a_local_branch_is_not_published() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "-q", "--track", "feat", "main"]);

        let scanned = published(&top, "feat").await;

        assert_eq!(scanned.untracked_own_name, None);
        assert_eq!(scanned.followed, None);
    }
}
