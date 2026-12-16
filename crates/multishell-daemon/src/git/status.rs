//! What a worktree holds against its branch, for the sidebar's badge: one
//! list of changes, every count a sum over it. See
//! Docs/design/worktrees/line-count-badge.md.

mod file_lines;
mod file_marks;
mod porcelain;
mod untracked_lines;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use multishell_core::model::settings::{DiffAlgorithm, GitStatusIndicator};
use serde::{Deserialize, Serialize};

use super::{
    DefaultBranch, GitRefusal, UpdateMethod, count_in, lines, output_of, unfinished_update,
};
use file_lines::{LineCounts, parse_numstat};
use file_marks::{contents_mark, listing_mark};

pub use file_lines::FileLines;
pub(crate) use file_lines::numstat_record;
pub use file_marks::FileMarks;
use porcelain::StatusEntry;

pub(crate) use untracked_lines::{UntrackedLineMemo, count_untracked_lines};

/// What `git status` says of a worktree now. Runtime only, so no stale badge
/// survives a relaunch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorktreeStatus {
    /// `None` when detached.
    pub branch: Option<String>,
    /// What `ahead` and `behind` count against, `origin/main` and the like;
    /// where `None`, `ahead` may count past the default branch.
    pub upstream: Option<String>,
    /// The branch has no commit yet.
    pub is_unborn: bool,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicted: usize,
    pub ahead: usize,
    pub behind: usize,
    /// Files with any change, every new file in a new folder among them. A
    /// file both staged and modified counts once.
    pub changed_files: usize,
    /// Against `HEAD`, an untracked file's whole contents counted as added.
    pub insertions: usize,
    pub deletions: usize,
    /// Changed with no line to show: binary, a mode change, too big to read.
    pub unscored_files: usize,
    /// A merge or rebase stopped partway, whoever began it; `conflicted` says
    /// how many paths it left unmerged.
    pub unfinished_update: Option<UpdateMethod>,
    pub marks: FileMarks,
}

impl WorktreeStatus {
    pub fn is_dirty(&self) -> bool {
        self.changed_files > 0
    }

    pub fn is_clean_and_in_sync(&self) -> bool {
        self.changed_files == 0 && self.ahead == 0 && self.behind == 0
    }

    /// Whether `ahead` is counted past `base`, git having no upstream; never
    /// for a checkout of a local base or of a branch with no commit yet.
    pub(crate) fn counts_ahead_past(&self, base: &DefaultBranch) -> bool {
        self.upstream.is_none()
            && !self.is_unborn
            && self
                .branch
                .as_ref()
                .is_some_and(|branch| *branch != base.short_name)
    }

    fn set_lines(&mut self, changes: impl IntoIterator<Item = FileLines>) {
        let counts = LineCounts::summing(changes);
        self.insertions = counts.insertions;
        self.deletions = counts.deletions;
        self.unscored_files = counts.unscored_files;
    }
}

/// What the badge counts and how diffs match lines, from the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusCounting {
    pub indicator: GitStatusIndicator,
    pub algorithm: DiffAlgorithm,
}

/// Each change as status prints it, `M src/a.js` or `? notes.md`, a new folder as one.
pub(crate) async fn uncommitted_changes(
    git: &Path,
    folder: &Path,
) -> Result<Vec<String>, GitRefusal> {
    let arguments = [
        "--no-optional-locks",
        "status",
        "--porcelain=v2",
        "-z",
        "--no-renames",
    ];
    let output = output_of(git, folder, &arguments).await?;
    let (_, entries) = porcelain::parse(&output.standard_output);
    Ok(entries.iter().map(StatusEntry::uncommitted_line).collect())
}

/// Any checkout's status. Every read passes `--no-optional-locks`, or a plain
/// `git status` takes `index.lock` and fails the user's own commit.
pub(crate) async fn read_status(
    git: &Path,
    folder: &Path,
    counting: StatusCounting,
    base: Option<&DefaultBranch>,
    memo: &UntrackedLineMemo,
) -> Result<WorktreeStatus, GitRefusal> {
    let arguments = [
        "--no-optional-locks",
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--no-renames",
    ];
    let output = output_of(git, folder, &arguments).await?;
    let (mut status, entries) = porcelain::parse(&output.standard_output);
    status.unfinished_update = unfinished_update(folder).await;
    if let Some(base) = base.filter(|base| status.counts_ahead_past(base)) {
        status.ahead = unpushed_commit_count(git, folder, base).await?;
    }
    let tracked: Vec<StatusEntry> = entries
        .iter()
        .filter(|entry| !entry.is_untracked())
        .cloned()
        .collect();
    let mut changes = tracked_changes(git, folder, &tracked, counting, status.is_unborn).await;
    let mut changed: Vec<PathBuf> = tracked.iter().map(|it| folder.join(&it.path)).collect();
    let mut new_files = Vec::new();
    // Kept at status's collapsed count where the list fails, so a tree with
    // new files never reads as clean.
    if tracked.len() < entries.len()
        && let Some(listed) = untracked_output(git, folder).await
    {
        let (count, paths) = counted_paths(&listed, untracked_lines::FILE_LIMIT);
        new_files = listed;
        changed.extend(paths.iter().map(|it| folder.join(it)));
        status.untracked = count;
        status.changed_files = tracked.len() + count;
        if counting.indicator == GitStatusIndicator::StagedAndUnstaged {
            let folder = folder.to_path_buf();
            let memo = memo.clone();
            let counted = tokio::task::spawn_blocking(move || {
                untracked_lines::count_untracked_lines(&paths, &folder, Some(&memo))
            })
            .await
            .map_err(|error| GitRefusal(error.to_string()))?;
            changes.extend(counted);
        }
    }
    status.marks = FileMarks {
        listing: listing_mark(&output.standard_output, &changes, &new_files),
        contents: contents_mark(changed, base).await,
    };
    status.set_lines(changes);
    Ok(status)
}

/// A branch never pushed has no upstream for git to count against, so its
/// unpushed commits are those past the base that no remote holds.
async fn unpushed_commit_count(
    git: &Path,
    folder: &Path,
    base: &DefaultBranch,
) -> Result<usize, GitRefusal> {
    let arguments = [
        "rev-list",
        "--count",
        "HEAD",
        "--not",
        &base.full_name,
        "--remotes",
        "--",
    ];
    let output = output_of(git, folder, &arguments).await?;
    count_in(&output.standard_output).ok_or_else(|| GitRefusal::of(&output, &arguments))
}

/// Joined to status by path. `--cached` under Staged Only, and the fallback
/// where the count since the last commit fails.
async fn tracked_changes(
    git: &Path,
    folder: &Path,
    entries: &[StatusEntry],
    counting: StatusCounting,
    is_unborn: bool,
) -> Vec<FileLines> {
    let counted: Vec<&StatusEntry> = entries
        .iter()
        .filter(|entry| {
            counting.indicator == GitStatusIndicator::StagedAndUnstaged || entry.is_staged()
        })
        .collect();
    // A diff's lines are looked up only by these, and stat every tracked file.
    if counted.is_empty() {
        return Vec::new();
    }
    let algorithm = format!("--diff-algorithm={}", counting.algorithm.git_name());
    // `--diff-filter=u` drops unmerged paths, which print `0 0`. Renames and
    // the algorithm are set so a user's own config cannot move the counts.
    let options = [
        "--numstat",
        "-z",
        "--diff-filter=u",
        "--no-renames",
        algorithm.as_str(),
    ];
    let since_last_commit = match counting.indicator {
        GitStatusIndicator::StagedAndUnstaged => {
            numstat_since_last_commit(git, folder, &options, is_unborn).await
        }
        GitStatusIndicator::StagedOnly => None,
    };
    let numstat = match since_last_commit {
        Some(output) => Some(output),
        None => {
            let mut cached = vec!["--no-optional-locks", "diff"];
            cached.extend(options);
            cached.push("--cached");
            succeeded_output(git, folder, &cached).await
        }
    };
    let lines_by_path: HashMap<String, FileLines> =
        numstat.as_deref().map(parse_numstat).unwrap_or_default();
    counted
        .into_iter()
        .map(|entry| match entry.is_unmerged() {
            true => FileLines::NotCounted,
            false => lines_by_path
                .get(&entry.path)
                .copied()
                .unwrap_or(FileLines::NotCounted),
        })
        .collect()
}

/// `diff-index`, as `diff HEAD` writes a new index the watcher reads as a
/// change; before the first commit, from the empty tree.
async fn numstat_since_last_commit(
    git: &Path,
    folder: &Path,
    options: &[&str],
    is_unborn: bool,
) -> Option<Vec<u8>> {
    let mut arguments = vec!["--no-optional-locks", "diff-index"];
    arguments.extend(options);
    // Only where status said HEAD is unborn: after any other failure the
    // empty tree would count the whole checkout as added.
    let empty_tree;
    if is_unborn {
        let output = succeeded_output(git, folder, &["hash-object", "-t", "tree", "/dev/null"]);
        empty_tree = lines(&output.await?).into_iter().next()?;
        arguments.push(&empty_tree);
    } else {
        arguments.push("HEAD");
    }
    succeeded_output(git, folder, &arguments).await
}

/// Every new file counted, and the first `kept` of them.
pub(crate) async fn untracked_files(
    git: &Path,
    folder: &Path,
    kept: usize,
) -> Option<(usize, Vec<PathBuf>)> {
    let output = untracked_output(git, folder).await?;
    Some(counted_paths(&output, kept))
}

/// As `-uall` lists them, without costing the untracked cache.
async fn untracked_output(git: &Path, folder: &Path) -> Option<Vec<u8>> {
    let arguments = [
        "--no-optional-locks",
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
    ];
    succeeded_output(git, folder, &arguments).await
}

fn counted_paths(output: &[u8], kept: usize) -> (usize, Vec<PathBuf>) {
    let records = output.split(|byte| *byte == 0).filter(|it| !it.is_empty());
    let count = records.clone().count();
    let paths = records
        .take(kept)
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .collect();
    (count, paths)
}

/// A read where a repository that cannot answer is a badge not drawn.
async fn succeeded_output(git: &Path, folder: &Path, arguments: &[&str]) -> Option<Vec<u8>> {
    let output = output_of(git, folder, arguments).await.ok()?;
    Some(output.standard_output)
}

#[cfg(test)]
mod tests;
