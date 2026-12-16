//! Whether a worktree's branch has landed on the default branch: five reads
//! behind the three ways work lands, none of them writing. See
//! Docs/design/merged-branch.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::branch_scan::{BranchScan, LOCAL_PREFIX};
use super::{count_in, lines, output_of};

/// How many branches' reads run at once across every project a watch holds:
/// a width per project started 32 gits a round after a fetch moved four bases.
const READ_WIDTH: usize = 8;

/// The slots every project's per-branch reads share.
pub(crate) fn merge_read_slots() -> Arc<Semaphore> {
    Arc::new(Semaphore::new(READ_WIDTH))
}

/// How a branch was found to have landed. All but `UpstreamGone` are proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MergeEvidence {
    /// Every commit is reachable from the base: a merge commit or a fast-forward.
    Ancestor,
    /// The base has an equivalent patch for every commit: a rebase-merge.
    PatchEquivalent,
    /// Upstream gone and the base moved on: what a squash merge leaves.
    UpstreamGone,
    /// The host merged a pull request headed by the branch's tip. The app's own
    /// finding: the git watch that sends these never asks a host.
    PullRequest { number: u64 },
}

/// A branch's verdict; a branch with none is unknown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MergeState {
    /// Landed `into` a ref named as git prints it short, `origin/main`.
    Merged {
        evidence: MergeEvidence,
        into: String,
    },
    Unmerged,
}

/// A branch's verdict, and the commit the branch was at when it was reached.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeVerdict {
    pub state: MergeState,
    pub branch_tip: String,
}

/// A branch's verdict and what it cost; `None` where a read failed, so no
/// verdict is reached rather than a wrong one recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MergeReading {
    pub(crate) state: Option<MergeState>,
    pub(crate) cost: Duration,
}

/// Each of `branches`' verdict, in merged-branch.md's order of reads. Empty
/// where the scan found no default branch or the first read failed.
pub(crate) async fn read_merges(
    git: &Path,
    project: &Path,
    branches: &[String],
    scan: &BranchScan,
    slots: &Arc<Semaphore>,
) -> HashMap<String, MergeReading> {
    let Some(base) = &scan.default_branch else {
        return HashMap::new();
    };
    if branches.is_empty() {
        return HashMap::new();
    }
    // A failed read taken as an answer recorded every branch as unmerged
    // until it next moved.
    let Some(merged) = merged_branches(git, project, &base.full_name).await else {
        return HashMap::new();
    };
    let verdict = Arc::new(Verdict {
        git: git.to_path_buf(),
        project: project.to_path_buf(),
        base_ref: base.full_name.clone(),
        into: base.short_name.clone(),
        merged,
        gone_upstreams: scan.gone_upstreams.clone(),
    });
    let mut reads = JoinSet::new();
    for branch in branches.iter().cloned() {
        let (verdict, slots) = (verdict.clone(), slots.clone());
        reads.spawn(async move {
            let _slot = slots.acquire().await.ok()?;
            let started = Instant::now();
            let state = verdict.of(&branch).await;
            let cost = started.elapsed();
            Some((branch, MergeReading { state, cost }))
        });
    }
    let mut readings = HashMap::new();
    while let Some(reading) = reads.join_next().await {
        readings.extend(reading.ok().flatten());
    }
    readings
}

struct Verdict {
    git: PathBuf,
    project: PathBuf,
    base_ref: String,
    into: String,
    merged: HashSet<String>,
    gone_upstreams: HashSet<String>,
}

impl Verdict {
    async fn of(&self, branch: &str) -> Option<MergeState> {
        let local = format!("{LOCAL_PREFIX}{branch}");
        if self.merged.contains(branch) {
            // Reachable from the base, it has landed or never left; the reflog
            // separates them.
            return Some(match self.has_work_of_its_own(&local).await? {
                true => self.landed(MergeEvidence::Ancestor),
                false => MergeState::Unmerged,
            });
        }
        if self.is_patch_equivalent(&local).await? {
            return Some(self.landed(MergeEvidence::PatchEquivalent));
        }
        // `branch.<name>` config outlives its branch, so a gone upstream is not
        // enough alone; see merged-branch.md.
        if !self.gone_upstreams.contains(branch) || !self.is_behind(&local).await? {
            return Some(MergeState::Unmerged);
        }
        Some(match self.changes_are_on_base(&local).await? {
            true => self.landed(MergeEvidence::UpstreamGone),
            false => MergeState::Unmerged,
        })
    }

    fn landed(&self, evidence: MergeEvidence) -> MergeState {
        MergeState::Merged {
            evidence,
            into: self.into.to_owned(),
        }
    }

    async fn output(&self, arguments: &[&str]) -> Option<Vec<u8>> {
        let output = output_of(&self.git, &self.project, arguments).await.ok()?;
        Some(output.standard_output)
    }

    /// `%H` beside the subject, as a rebase's finish is judged by where the
    /// branch came to rest; `--`, or a branch named like a path fails.
    async fn has_work_of_its_own(&self, local: &str) -> Option<bool> {
        let output = self
            .output(&["log", "-g", "--format=%H %gs", local, "--"])
            .await?;
        Some(reflog_shows_work(&String::from_utf8_lossy(&output)))
    }

    async fn is_patch_equivalent(&self, local: &str) -> Option<bool> {
        let output = self.output(&["cherry", &self.base_ref, local]).await?;
        Some(every_patch_landed(&String::from_utf8_lossy(&output)))
    }

    /// Whether the base holds a commit the branch has not, telling an
    /// upstream deleted on a merge from one never there.
    async fn is_behind(&self, local: &str) -> Option<bool> {
        let range = format!("{local}..{}", self.base_ref);
        let output = self
            .output(&["rev-list", "--count", "-n", "1", &range, "--"])
            .await?;
        count_in(&output).map(|count| count > 0)
    }

    /// Whether the base reads as the branch wherever the branch changed
    /// anything, measured from the fork: what a squash merge leaves.
    async fn changes_are_on_base(&self, local: &str) -> Option<bool> {
        let since_fork = format!("{}...{local}", self.base_ref);
        let own = self.changed_paths(&[&since_fork]).await?;
        let differing = self.changed_paths(&[&self.base_ref, local]).await?;
        Some(own.is_disjoint(&differing))
    }

    /// The flags list a rename's old name and a submodule the config ignores.
    async fn changed_paths(&self, revisions: &[&str]) -> Option<HashSet<Vec<u8>>> {
        let mut arguments = vec![
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=none",
        ];
        arguments.extend(revisions);
        arguments.push("--");
        let output = self.output(&arguments).await?;
        Some(
            output
                .split(|byte| *byte == 0)
                .filter(|it| !it.is_empty())
                .map(<[u8]>::to_vec)
                .collect(),
        )
    }
}

/// The branches `base_ref` reaches; `lstrip=2`, as `:short` answers `heads/x`
/// where a tag ties.
async fn merged_branches(git: &Path, project: &Path, base_ref: &str) -> Option<HashSet<String>> {
    let arguments = [
        "branch",
        "--merged",
        base_ref,
        "--format=%(refname:lstrip=2)",
    ];
    let output = output_of(git, project, &arguments).await.ok()?;
    Some(lines(&output.standard_output).into_iter().collect())
}

/// Whether any `log -g --format=%H %gs` entry records work of the branch's
/// own. A deny list of arrivals; anything unlisted reads as work.
fn reflog_shows_work(output: &str) -> bool {
    output.split('\n').any(|line| {
        let entry = line.trim_matches(|it: char| it == ' ' || it == '\r');
        let (tip, message) = entry.split_once(' ').unwrap_or((entry, ""));
        let message = message.trim();
        !message.is_empty() && !is_arrival(message, tip)
    })
}

/// Read as git writes them, `<action>: <detail>`. The detail is read only
/// for merge, pull and a rebase's finish, or a commit subject could pose as one.
fn is_arrival(message: &str, tip: &str) -> bool {
    let (action, detail) = message.split_once(':').unwrap_or((message, ""));
    let detail = detail.trim();
    // git writes a rename or copy as `Branch: renamed …`, capitalised.
    if matches!(action, "branch" | "Branch" | "reset" | "clone") || action.starts_with("fetch") {
        return true;
    }
    if action.ends_with("(finish)") && rebase_replayed_nothing(detail, tip) {
        return true;
    }
    (action.starts_with("merge") || action.starts_with("pull"))
        && detail.eq_ignore_ascii_case("Fast-forward")
}

/// `<ref> onto <id>`: a branch that came to rest on the commit it was rebased
/// onto had nothing to replay.
fn rebase_replayed_nothing(detail: &str, tip: &str) -> bool {
    let words: Vec<&str> = detail.split(' ').filter(|it| !it.is_empty()).collect();
    let [.., onto, target] = words.as_slice() else {
        return false;
    };
    *onto == "onto" && target.chars().all(|it| it.is_ascii_hexdigit()) && tip == *target
}

/// `git cherry <base> <branch>`: every line a `-` means a rebase-merge landed
/// it. Nothing printed is no answer, as cherry skips merge commits.
fn every_patch_landed(output: &str) -> bool {
    let mut landed = false;
    for line in output.lines().map(str::trim).filter(|it| !it.is_empty()) {
        if line.starts_with('+') {
            return false;
        }
        landed |= line.starts_with('-');
    }
    landed
}

#[cfg(test)]
mod tests;
