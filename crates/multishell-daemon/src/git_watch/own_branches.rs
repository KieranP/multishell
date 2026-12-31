//! What each scan tells the app's reads of the services: the branches worktrees have
//! out and where each was pushed. Only git's reflogs tell that from where it was cut.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use multishell_git::{
    BranchScan, BranchUpstream, PublishedBranches, ReflogAnswers, USUAL_DEFAULT_BRANCH,
    own_upstreams,
};
use serde::{Deserialize, Serialize};

use super::{Finished, GitStateEvent, GitWatch, WatchedWorktree};

/// The branches worktrees have out, as a scan of the project's refs found them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedOutBranches {
    pub trunk: String,
    /// Each its branch's own, by the local branch.
    pub upstreams: HashMap<String, BranchUpstream>,
    pub tips: HashMap<String, String>,
}

#[derive(Default)]
pub(super) struct OwnBranches {
    /// The newest scan's own number: an older one's reflog reads are dropped.
    newest_scan: u64,
    reflogs: ReflogAnswers,
    was_fetched: bool,
}

pub(super) struct OwnBranchesRead {
    scan: u64,
    branches: CheckedOutBranches,
    reflogs: ReflogAnswers,
}

impl OwnBranches {
    pub(super) fn note_fetch(&mut self) {
        self.was_fetched = true;
    }

    /// `None` where a newer scan has begun since.
    fn take(&mut self, read: OwnBranchesRead) -> Option<CheckedOutBranches> {
        self.reflogs = read.reflogs;
        (self.newest_scan == read.scan).then_some(read.branches)
    }

    fn event(&mut self, project: &Path, branches: Option<CheckedOutBranches>) -> GitStateEvent {
        GitStateEvent::ServiceBranches {
            project: project.to_path_buf(),
            branches,
            follows_fetch: std::mem::take(&mut self.was_fetched),
        }
    }
}

/// The branches of worktrees this app made, not of a checkout made by hand.
fn branches_made_here(worktrees: &[WatchedWorktree]) -> HashSet<String> {
    let made_here = worktrees.iter().filter(|it| it.is_in_worktree_folder);
    made_here.filter_map(|it| it.branch.clone()).collect()
}

impl GitWatch {
    pub(super) fn read_own_branches(
        &mut self,
        project: &Path,
        scan: Option<&BranchScan>,
        published: Option<PublishedBranches>,
    ) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.own_branches.newest_scan += 1;
        let (Some(git), Some(scan), Some(published)) = (self.git.clone(), scan, published) else {
            self.outbox.push(watch.own_branches.event(project, None));
            return;
        };
        let default_branch = scan.default_branch.as_ref();
        let trunk = default_branch.map_or(USUAL_DEFAULT_BRANCH, |it| &it.name_without_remote);
        let trunk = trunk.to_owned();
        let made_here = branches_made_here(&watch.order.worktrees);
        let (scan, mut reflogs) = (
            watch.own_branches.newest_scan,
            watch.own_branches.reflogs.clone(),
        );
        let (project, finished) = (project.to_path_buf(), self.finished.clone());
        tokio::spawn(async move {
            let tips = published
                .iter()
                .map(|(name, branch)| (name.clone(), branch.tip.clone()))
                .collect();
            let upstreams =
                own_upstreams(&git, &project, published, &trunk, &made_here, &mut reflogs).await;
            let read = OwnBranchesRead {
                scan,
                branches: CheckedOutBranches {
                    trunk,
                    upstreams,
                    tips,
                },
                reflogs,
            };
            let _watch_ended = finished.send(Finished::OwnBranches { project, read });
        });
    }

    pub(super) fn take_own_branches(&mut self, project: &Path, read: OwnBranchesRead) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if let Some(branches) = watch.own_branches.take(read) {
            self.outbox
                .push(watch.own_branches.event(project, Some(branches)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(scan: u64) -> OwnBranchesRead {
        OwnBranchesRead {
            scan,
            branches: CheckedOutBranches {
                trunk: "main".to_owned(),
                upstreams: HashMap::new(),
                tips: HashMap::new(),
            },
            reflogs: ReflogAnswers::default(),
        }
    }

    #[test]
    fn a_scan_is_dropped_once_a_newer_one_has_begun() {
        let mut own_branches = OwnBranches {
            newest_scan: 2,
            ..OwnBranches::default()
        };

        assert!(own_branches.take(read(1)).is_none());
        assert!(own_branches.take(read(2)).is_some());
    }

    #[test]
    fn only_a_worktree_in_the_worktree_folder_was_made_here() {
        let worktree = |branch: &str, is_in_worktree_folder| WatchedWorktree {
            branch: Some(branch.to_owned()),
            is_in_worktree_folder,
            ..WatchedWorktree::default()
        };

        let made_here = branches_made_here(&[worktree("feat", true), worktree("main", false)]);

        assert_eq!(made_here, HashSet::from(["feat".to_owned()]));
    }
}
