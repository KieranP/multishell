//! When a project's branches are scanned, and what a scan that lands tells the app. See
//! docs/design/worktrees/watching-and-status-reads.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use multishell_git::{
    BranchScan, DefaultBranch, PublishedBranches, branch_refs, published_branches, scan_refs,
};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::{AskTiming, Finished, GitStateEvent, GitWatch, WatchedProject};

impl GitWatch {
    /// One round: the projects' merge re-asks share one budget.
    pub(super) fn scan_every_project(&mut self) {
        self.merge_log.begin_round();
        // A scan only the front asks for; a flag left set would bill a later
        // lone scan to this round.
        if !self.order.is_frontmost {
            return;
        }
        let projects: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for project in projects {
            if let Some(watch) = self.projects.get_mut(&project) {
                watch.merges_share_round = true;
            }
            self.ask_for_scan(&project, AskTiming::AtOnce);
        }
    }

    pub(super) fn ask_for_scan(&mut self, project: &Path, timing: AskTiming) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if watch.is_scanning {
            watch.scans_again = true;
            return;
        }
        let due = Instant::now() + timing.delay();
        watch.scan_due = Some(watch.scan_due.map_or(due, |current| current.min(due)));
    }

    /// A scan under way may have read the refs before what it is asked over.
    pub(super) fn force_scan(&mut self, project: &Path, reply: oneshot::Sender<()>) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.branch_askers.next_scan.push(reply);
        if !watch.is_scanning {
            self.start_scan(project);
        }
    }

    pub(super) fn start_scan(&mut self, project: &Path) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        // Left due with no git to run, it would wake the watch at once forever.
        watch.scan_due = None;
        let askers = std::mem::take(&mut watch.branch_askers.next_scan);
        let Some(git) = self.git.clone().filter(|_| !watch.is_missing) else {
            self.askers_to_answer.extend(askers);
            return;
        };
        watch.branch_askers.this_scan.extend(askers);
        watch.is_scanning = true;
        let override_name = watch.order.default_branch_override.clone();
        watch.scanned_override.clone_from(&override_name);
        let checked_out: HashSet<String> = watch
            .order
            .worktrees
            .iter()
            .filter_map(|it| it.branch.clone())
            .collect();
        let (folder, finished) = (project.to_path_buf(), self.finished.clone());
        let slots = self.scan_slots.clone();
        tokio::spawn(async move {
            let _slot = slots.acquire_owned().await;
            let scan = async {
                let refs = branch_refs(&git, &folder).await?;
                let scan = scan_refs(&git, &folder, &refs, override_name.as_deref()).await?;
                Some(Box::new((scan, published_branches(&refs, &checked_out))))
            }
            .await;
            let _watch_ended = finished.send(Finished::Scan {
                project: folder,
                scan,
            });
        });
    }

    pub(super) fn finish_scan(
        &mut self,
        project: &Path,
        scan: Option<(BranchScan, PublishedBranches)>,
    ) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.is_scanning = false;
        let scans_again = std::mem::take(&mut watch.scans_again);
        if watch.scanned_override != watch.order.default_branch_override {
            let askers = std::mem::take(&mut watch.branch_askers.this_scan);
            watch.branch_askers.next_scan.extend(askers);
            self.start_scan(project);
            return;
        }
        let (scan, published) = scan.unzip();
        self.read_own_branches(project, scan.as_ref(), published);
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if let Some(scan) = scan {
            let old_base = watch.scan.as_ref().and_then(|it| it.default_branch.clone());
            let new_base = scan.default_branch.clone();
            let branches = GitStateEvent::Branches {
                project: project.to_path_buf(),
                default_branch: scan.default_branch.clone(),
                detected_default_branch: scan
                    .detected_default_branch
                    .as_ref()
                    .map(|it| it.name_without_remote.clone()),
                last_commits: scan
                    .branches
                    .iter()
                    .filter_map(|(name, branch)| Some((name.clone(), branch.last_commit?)))
                    .collect(),
                tips: tips_of_worktrees(&watch.order, &scan),
            };
            if watch.reported_branches.as_ref() != Some(&branches) {
                self.outbox.push(branches.clone());
                watch.reported_branches = Some(branches);
            }
            watch.scan = Some(scan);
            let name = |base: &Option<DefaultBranch>| base.as_ref().map(|it| it.full_name.clone());
            self.tell_marks_from_base(project);
            // Its tip moving is a change in `.git`, which reads every row by itself.
            if name(&old_base) != name(&new_base) {
                self.read_rows_counted_past(&[old_base, new_base], project);
            }
            self.read_stale_verdicts(project);
        }
        if let Some(watch) = self.projects.get_mut(project) {
            let askers = std::mem::take(&mut watch.branch_askers.this_scan);
            watch.branch_askers.merges.extend(askers);
            if !watch.branch_askers.next_scan.is_empty() {
                self.start_scan(project);
            } else if scans_again {
                self.ask_for_scan(project, AskTiming::OnceSettled);
            }
        }
        self.answer_once_merges_are_read(project);
    }

    pub(super) fn default_branch_of(&self, project: &Path) -> Option<&DefaultBranch> {
        let scan = self.projects.get(project)?.scan.as_ref()?;
        scan.default_branch.as_ref()
    }
}

fn tips_of_worktrees(project: &WatchedProject, scan: &BranchScan) -> HashMap<String, String> {
    project
        .worktrees
        .iter()
        .filter_map(|worktree| {
            let branch = worktree.branch.as_ref()?;
            Some((branch.clone(), scan.branches.get(branch)?.tip.clone()))
        })
        .collect()
}
