//! What a worktree holds against its branch, for the sidebar's badge: one list of changes, every
//! count a sum over it. See docs/design/worktrees/line-count-badge.md.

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

use super::file_change::{FileChange, FileLines};
use super::head::empty_tree;
use super::output_text::nul_records;
use super::{
    DefaultBranch, GitRefusal, UpdateMethod, count_in, output_of, unfinished_update_method,
};
use file_lines::{LineCounts, parse_numstat};
use file_marks::{contents_mark, listing_mark};

pub(crate) use file_lines::numstat_record;
pub use file_marks::FileMarks;
use porcelain::StatusEntry;

pub(crate) use untracked_lines::count_untracked_lines;
pub use untracked_lines::{UntrackedLineMemo, is_binary};

const STATUS_WITH_BRANCH: [&str; 6] = [
    "--no-optional-locks",
    "status",
    "--porcelain=v2",
    "-z",
    "--branch",
    "--no-renames",
];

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
    pub fn counts_ahead_past(&self, base: &DefaultBranch) -> bool {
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
pub async fn uncommitted_changes(git: &Path, folder: &Path) -> Result<Vec<String>, GitRefusal> {
    let entries = uncommitted_entries(git, folder).await?;
    Ok(entries.iter().map(StatusEntry::uncommitted_line).collect())
}

/// Every new file in a new folder, as the sidebar's badge counts them;
/// status's one entry for the folder where the list fails.
pub async fn changed_file_count(git: &Path, folder: &Path) -> Result<usize, GitRefusal> {
    let entries = uncommitted_entries(git, folder).await?;
    let tracked = entries.iter().filter(|it| !it.is_untracked()).count();
    if tracked == entries.len() {
        return Ok(tracked);
    }
    Ok(match untracked_files(git, folder, 0).await {
        Some((untracked, _)) => tracked + untracked,
        None => entries.len(),
    })
}

/// Renames off, so a renamed file is both its paths.
async fn uncommitted_entries(git: &Path, folder: &Path) -> Result<Vec<StatusEntry>, GitRefusal> {
    let arguments = [
        "--no-optional-locks",
        "status",
        "--porcelain=v2",
        "-z",
        "--no-renames",
    ];
    let output = output_of(git, folder, &arguments).await?;
    let (_, entries) = porcelain::parse(&output.standard_output);
    Ok(entries)
}

/// Each tracked change `git status` names, one whose lines git cannot count left uncounted.
/// New files are asked for too: leaving them out hides a submodule that holds only those.
pub(crate) async fn tracked_changes_by_status(
    git: &Path,
    folder: &Path,
    counting: StatusCounting,
) -> Result<Vec<FileChange>, GitRefusal> {
    let output = output_of(git, folder, &STATUS_WITH_BRANCH).await?;
    let (status, mut entries) = porcelain::parse(&output.standard_output);
    entries.retain(|entry| !entry.is_untracked());
    let changes = tracked_changes(git, folder, &entries, counting, status.is_unborn).await;
    Ok(changes
        .into_iter()
        .map(|(entry, lines)| FileChange {
            path: entry.path.clone(),
            kind: entry.change_kind(counting.indicator),
            lines,
        })
        .collect())
}

/// Any checkout's status. Every read passes `--no-optional-locks`, or a plain
/// `git status` takes `index.lock` and fails the user's own commit.
pub async fn read_status(
    git: &Path,
    folder: &Path,
    counting: StatusCounting,
    base: Option<&DefaultBranch>,
    memo: &UntrackedLineMemo,
) -> Result<WorktreeStatus, GitRefusal> {
    let output = output_of(git, folder, &STATUS_WITH_BRANCH).await?;
    let (mut status, entries) = porcelain::parse(&output.standard_output);
    status.unfinished_update = unfinished_update_method(folder).await;
    if let Some(base) = base.filter(|base| status.counts_ahead_past(base)) {
        status.ahead = unpushed_commit_count(git, folder, base).await?;
    }
    let (new_entries, tracked): (Vec<StatusEntry>, Vec<StatusEntry>) =
        entries.into_iter().partition(StatusEntry::is_untracked);
    let mut changes: Vec<FileLines> =
        tracked_changes(git, folder, &tracked, counting, status.is_unborn)
            .await
            .into_iter()
            .map(|(_, lines)| lines)
            .collect();
    let mut changed: Vec<PathBuf> = tracked.iter().map(|it| folder.join(&it.path)).collect();
    let mut new_files = Vec::new();
    // Kept at status's collapsed count where the list fails, so a tree with
    // new files never reads as clean.
    if !new_entries.is_empty()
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
            .map_err(|error| GitRefusal::Unanswered(error.to_string()))?;
            changes.extend(counted);
        }
    }
    status.marks = FileMarks {
        listing: listing_mark(&output.standard_output, &changes, &new_files),
        contents: contents_mark(changed).await,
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
async fn tracked_changes<'a>(
    git: &Path,
    folder: &Path,
    entries: &'a [StatusEntry],
    counting: StatusCounting,
    is_unborn: bool,
) -> Vec<(&'a StatusEntry, FileLines)> {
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
        .map(|entry| {
            let lines = match entry.is_unmerged() {
                true => None,
                false => lines_by_path.get(&entry.path).copied(),
            };
            (entry, lines.unwrap_or(FileLines::NotCounted))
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
    let empty;
    if is_unborn {
        empty = empty_tree(git, folder).await.ok()?;
        arguments.push(&empty);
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
    let count = nul_records(output).count();
    let paths = nul_records(output)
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
