//! Where each branch is published on a remote: what its pull request and runs
//! are filed under. See Docs/design/services/branch-matching.md.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::branch_scan::{BranchRef, LOCAL_PREFIX, REMOTE_PREFIX};

/// The repository itself, as a branch tracking a local one names its remote.
const THIS_REPOSITORY: &str = ".";
/// Where git pushes when nothing names a remote.
const USUAL_REMOTE: &str = "origin";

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
    pub(crate) fn remote_tracking_name(&self) -> String {
        format!("{}/{}", self.remote, self.branch)
    }
}

/// What one scan says of where the branches asked about are published.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PublishedBranches {
    pub(crate) upstreams: HashMap<String, BranchUpstream>,
    /// What a branch follows, `None` for nothing, where `upstreams` names its own
    /// name untracked: that counts only once the branch held its tip.
    pub(crate) fallbacks: HashMap<String, Option<BranchUpstream>>,
    pub(crate) tips: HashMap<String, String>,
}

impl PublishedBranches {
    pub(crate) fn of(refs: &[BranchRef], branches: &HashSet<String>) -> PublishedBranches {
        let mut tips: HashMap<&str, &str> = HashMap::new();
        for reference in refs {
            tips.entry(&reference.full_name).or_insert(&reference.tip);
        }
        let mut published = PublishedBranches::default();
        for reference in refs {
            let Some(name) = reference.full_name.strip_prefix(LOCAL_PREFIX) else {
                continue;
            };
            if !branches.contains(name) || published.tips.contains_key(name) {
                continue;
            }
            published
                .tips
                .insert(name.to_owned(), reference.tip.clone());
            let followed = followed_branch(reference, name, &tips);
            let upstream = match untracked_own_name(reference, name, &tips) {
                Some(own) => {
                    published.fallbacks.insert(name.to_owned(), followed);
                    Some(own)
                }
                None => followed,
            };
            if let Some(upstream) = upstream {
                published.upstreams.insert(name.to_owned(), upstream);
            }
        }
        published
    }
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
    let remote_ref = reference.upstream.remote_ref.as_deref()?;
    Some(remote_ref.strip_prefix(LOCAL_PREFIX).unwrap_or(remote_ref))
}

fn push_remote(reference: &BranchRef) -> &str {
    reference
        .upstream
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
    use crate::git::branch_scan::branch_refs;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn with_remote(top: &Path, name: &str) {
        let folder = top.with_file_name(name);
        git_in(top, &["init", "-q", "--bare", folder.to_str().unwrap()]);
        git_in(top, &["remote", "add", name, folder.to_str().unwrap()]);
    }

    async fn published(top: &Path, branch: &str) -> PublishedBranches {
        let refs = branch_refs(&git_for_tests(), top).await.unwrap();
        PublishedBranches::of(&refs, &HashSet::from([branch.to_owned()]))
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
        with_remote(&top, "origin");
        git_in(&top, &["push", "-q", "-u", "origin", "main"]);
        git_in(&top, &["push", "-q", "origin", "main:feat", "main:alone"]);
        git_in(&top, &["branch", "-q", "--track", "feat", "origin/main"]);
        git_in(&top, &["branch", "-q", "--no-track", "alone", "main"]);
        let tip = git_in(&top, &["rev-parse", "main"]);

        let feat = published(&top, "feat").await;
        let alone = published(&top, "alone").await;

        assert_eq!(feat.upstreams["feat"], upstream("origin", "feat", &tip));
        assert_eq!(
            feat.fallbacks["feat"],
            Some(upstream("origin", "main", &tip))
        );
        assert_eq!(alone.upstreams["alone"], upstream("origin", "alone", &tip));
        assert_eq!(alone.fallbacks["alone"], None);
        assert_eq!(alone.upstreams.len(), 1);
    }

    #[tokio::test]
    async fn a_branch_tracking_its_own_name_has_nothing_to_fall_back_on_though_it_is_gone() {
        let (_scratch, top) = repository();
        with_remote(&top, "origin");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);

        let tracked = published(&top, "feat").await;
        git_in(&top, &["update-ref", "-d", "refs/remotes/origin/feat"]);
        let gone = published(&top, "feat").await;

        assert_eq!(tracked.upstreams["feat"].branch, "feat");
        assert!(tracked.upstreams["feat"].tip.is_some());
        assert!(tracked.fallbacks.is_empty());
        assert_eq!(gone.upstreams["feat"].tip, None);
    }

    #[tokio::test]
    async fn a_branch_pushing_to_a_fork_of_its_name_falls_back_on_the_branch_it_tracks() {
        let (_scratch, top) = repository();
        with_remote(&top, "origin");
        with_remote(&top, "fork");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        git_in(&top, &["push", "-q", "fork", "feat"]);
        git_in(&top, &["config", "branch.feat.pushRemote", "fork"]);
        let tip = git_in(&top, &["rev-parse", "feat"]);

        let scanned = published(&top, "feat").await;

        assert_eq!(scanned.upstreams["feat"], upstream("fork", "feat", &tip));
        assert_eq!(
            scanned.fallbacks["feat"],
            Some(upstream("origin", "feat", &tip))
        );
    }

    #[tokio::test]
    async fn a_branch_tracking_a_local_branch_is_not_published() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "-q", "--track", "feat", "main"]);

        assert!(published(&top, "feat").await.upstreams.is_empty());
    }
}
