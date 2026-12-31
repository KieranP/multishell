//! Which branches' merge verdicts have gone stale, and reading those again; see
//! docs/design/merged-branch.md.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use multishell_git::{BranchScan, MergeState, MergeVerdict, read_merges};

use super::merge_read_log::MergeReadKey;
use super::{Finished, GitStateEvent, GitWatch, ProjectWatch, WatchedProject};

/// What a merge verdict was reached on; it stands until one of these moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MergeBasis {
    base: String,
    base_tip: String,
    branch_tip: String,
    is_upstream_gone: bool,
}

impl GitWatch {
    pub(super) fn answer_once_merges_are_read(&mut self, project: &Path) {
        if let Some(watch) = self.projects.get_mut(project)
            && !watch.is_reading_merges
        {
            self.askers_to_answer
                .append(&mut watch.branch_askers.merges);
        }
    }

    /// Reads the verdicts whose basis moved, and drops those of branches no
    /// longer badgeable: gone, the trunk, primary, bare and detached worktrees.
    pub(super) fn read_stale_verdicts(&mut self, project: &Path) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if watch.is_reading_merges {
            watch.reads_merges_again = true;
            return;
        }
        let Some(scan) = watch.scan.clone() else {
            return;
        };
        let basis_by_branch = verdict_basis_by_branch(&watch.order, &scan);
        let gone: Vec<String> = watch
            .verdict_basis_by_branch
            .keys()
            .chain(watch.merges.keys())
            .filter(|branch| !basis_by_branch.contains_key(*branch))
            .cloned()
            .collect();
        for branch in &gone {
            self.merge_log.forget(&MergeReadKey::new(project, branch));
        }
        let before = watch.merges.len();
        watch
            .merges
            .retain(|branch, _| basis_by_branch.contains_key(branch));
        watch
            .verdict_basis_by_branch
            .retain(|branch, _| basis_by_branch.contains_key(branch));
        if watch.merges.len() != before {
            self.outbox.push(merges_event(project, watch));
        }
        let is_sharing_round = std::mem::take(&mut watch.merges_share_round);
        let moved: Vec<MergeReadKey> = basis_by_branch
            .iter()
            .filter(|(branch, basis)| watch.verdict_basis_by_branch.get(*branch) != Some(*basis))
            .map(|(branch, _)| MergeReadKey::new(project, branch))
            .collect();
        let Some(git) = self.git.clone() else {
            return;
        };
        if moved.is_empty() {
            return;
        }
        // The rest keep their stale basis, so a later round asks them.
        let admitted = self.merge_log.admit(&moved, is_sharing_round);
        let unread: HashMap<String, MergeBasis> = admitted
            .iter()
            .filter_map(|key| {
                let branch = key.branch().to_owned();
                Some((branch.clone(), basis_by_branch.get(&branch)?.clone()))
            })
            .collect();
        watch.is_reading_merges = true;
        let (folder, finished) = (project.to_path_buf(), self.finished.clone());
        let slots = self.merge_read_slots.clone();
        tokio::spawn(async move {
            let branches: Vec<String> = unread.keys().cloned().collect();
            let readings = read_merges(&git, &folder, &branches, &scan, &slots).await;
            let costs = readings
                .iter()
                .map(|(branch, reading)| (branch.clone(), reading.cost))
                .collect();
            let states = readings
                .into_iter()
                .filter_map(|(branch, reading)| {
                    let basis = unread.get(&branch)?.clone();
                    Some((branch, (reading.state?, basis)))
                })
                .collect();
            let _watch_ended = finished.send(Finished::Merges {
                project: folder,
                states,
                costs,
            });
        });
    }

    pub(super) fn finish_merges(
        &mut self,
        project: &Path,
        states: HashMap<String, (MergeState, MergeBasis)>,
        costs: HashMap<String, Duration>,
    ) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        let now = std::time::Instant::now();
        for (branch, cost) in costs {
            self.merge_log
                .remember(MergeReadKey::new(project, &branch), cost, now);
        }
        watch.is_reading_merges = false;
        let basis_by_branch = watch
            .scan
            .as_ref()
            .map(|scan| verdict_basis_by_branch(&watch.order, scan))
            .unwrap_or_default();
        // The reads name the trunk, not its tip, so one it moved under mixes two trunks.
        let current = states
            .into_iter()
            .filter(|(branch, (_, basis))| basis_by_branch.get(branch) == Some(basis));
        let mut is_changed = false;
        for (branch, (state, basis)) in current {
            let verdict = MergeVerdict {
                state,
                branch_tip: basis.branch_tip.clone(),
            };
            is_changed |= watch.merges.get(&branch) != Some(&verdict);
            watch.merges.insert(branch.clone(), verdict);
            watch.verdict_basis_by_branch.insert(branch, basis);
        }
        if is_changed {
            self.outbox.push(merges_event(project, watch));
        }
        if std::mem::take(&mut watch.reads_merges_again) {
            self.read_stale_verdicts(project);
        }
        self.answer_once_merges_are_read(project);
    }
}

fn merges_event(project: &Path, watch: &ProjectWatch) -> GitStateEvent {
    GitStateEvent::Merges {
        project: project.to_path_buf(),
        verdicts: watch.merges.clone(),
    }
}

/// Each badgeable worktree's branch and what its verdict rests on.
pub(super) fn verdict_basis_by_branch(
    project: &WatchedProject,
    scan: &BranchScan,
) -> HashMap<String, MergeBasis> {
    let Some(base) = &scan.default_branch else {
        return HashMap::new();
    };
    project
        .worktrees
        .iter()
        .filter(|worktree| !worktree.is_primary && !worktree.is_bare)
        .filter_map(|worktree| worktree.branch.clone())
        .filter(|branch| *branch != base.name_without_remote)
        .filter_map(|branch| {
            let scanned = scan.branches.get(&branch)?;
            let basis = MergeBasis {
                base: base.full_name.clone(),
                base_tip: base.tip.clone(),
                branch_tip: scanned.tip.clone(),
                is_upstream_gone: scanned.is_upstream_gone,
            };
            Some((branch, basis))
        })
        .collect()
}
