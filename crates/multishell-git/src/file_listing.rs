//! What the Files panel lists of a worktree: the index's paths, the new and
//! ignored ones, and each change with its lines. See docs/design/files/panel.md.

mod changes;
mod folder_contents;
#[cfg(test)]
mod tests;

use std::path::Path;

use multishell_core::model::settings::GitStatusIndicator;
use serde::{Deserialize, Serialize};

use super::file_change::FileChange;
use super::merge_base::merge_base;
use super::output_text::{nul_records, split_at_tab};
use super::status::{StatusCounting, UntrackedLineMemo, untracked_files};
use super::{GitRefusal, output_of};
use changes::{new_file_changes, tracked_changes_since};

pub use folder_contents::{FolderContents, FolderEntry, folder_contents};

/// Past this many tracked paths the footer says the list stops.
pub const TRACKED_PATH_LIMIT: usize = 200_000;
/// New files are all counted, and this many listed.
const UNTRACKED_PATH_LIMIT: usize = 50_000;
/// What git ignores is listed up to this many entries, with no footer past it.
const IGNORED_ENTRY_LIMIT: usize = 50_000;
/// `ls-files -s`'s mode for a submodule's commit.
pub(crate) const GITLINK_MODE: &[u8] = b"160000";
/// `ls-files -t`'s tag for a path a sparse checkout leaves off disk.
const SKIP_WORKTREE_TAG: &[u8] = b"S";

/// What the changes are counted from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangesSince {
    /// The last commit, as the badge counts.
    Head,
    /// Where `HEAD` left this base, the full ref name git is handed.
    BranchedFrom(String),
}

/// What the panel asks of a worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileListingOrder {
    pub since: ChangesSince,
    pub counting: StatusCounting,
    /// Show Hidden Files: what git ignores is listed too.
    pub lists_ignored: bool,
}

/// What the changes were counted from, as the footer says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListedComparison {
    Head,
    /// `None` where `HEAD` shares no history with the base, or has no commit,
    /// so the changes count from `HEAD`.
    Branch {
        merge_base: Option<String>,
    },
}

/// Paths are relative to the worktree, as git prints them; a name that is not
/// UTF-8 holds U+FFFD and cannot be opened.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileListing {
    pub tracked: Vec<String>,
    pub is_tracked_capped: bool,
    /// Tracked paths that are another repository's commit.
    pub submodules: Vec<String>,
    /// Tracked paths a sparse checkout leaves off disk.
    #[serde(default)]
    pub not_checked_out: Vec<String>,
    /// The first `UNTRACKED_PATH_LIMIT` new files.
    pub untracked: Vec<String>,
    pub untracked_count: usize,
    /// A folder git ignores whole ends in `/`.
    pub ignored: Vec<String>,
    pub changes: Vec<FileChange>,
    pub comparison: Option<ListedComparison>,
}

/// New and ignored files not listed leave their part empty; an index or changes not read fail the
/// whole. `memo` is the status reads', so a new file they counted is not read again.
pub async fn list_files(
    git: &Path,
    folder: &Path,
    order: &FileListingOrder,
    memo: &UntrackedLineMemo,
) -> Result<FileListing, GitRefusal> {
    let counting = match order.since {
        ChangesSince::Head => order.counting,
        // The index holds the branch's commits too, so what is staged alone says nothing here.
        ChangesSince::BranchedFrom(_) => StatusCounting {
            indicator: GitStatusIndicator::StagedAndUnstaged,
            ..order.counting
        },
    };
    let tracked_changes = async {
        let (base, comparison) = changes_base(git, folder, &order.since).await?;
        let changes = tracked_changes_since(git, folder, base.as_deref(), counting).await?;
        Ok((changes, comparison))
    };
    let ignored = async {
        match order.lists_ignored {
            true => ignored_entries(git, folder).await,
            false => Vec::new(),
        }
    };
    let (index, (mut changes, comparison), new_files, ignored) = tokio::try_join!(
        tracked_paths(git, folder),
        tracked_changes,
        async { Ok(untracked_files(git, folder, UNTRACKED_PATH_LIMIT).await) },
        async { Ok(ignored.await) },
    )?;
    let (untracked_count, new_files) = new_files.unwrap_or_default();
    if counting.indicator != GitStatusIndicator::StagedOnly {
        changes.extend(new_file_changes(folder, &new_files, memo).await);
    }
    let untracked = new_files
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    Ok(FileListing {
        tracked: index.paths,
        is_tracked_capped: index.is_capped,
        submodules: index.submodules,
        not_checked_out: index.not_checked_out,
        untracked,
        untracked_count,
        ignored,
        changes,
        comparison: Some(comparison),
    })
}

/// The index's paths, those of them that are submodules or off disk, and
/// whether it held more.
#[derive(Default)]
struct TrackedPaths {
    paths: Vec<String>,
    submodules: Vec<String>,
    not_checked_out: Vec<String>,
    is_capped: bool,
}

async fn tracked_paths(git: &Path, folder: &Path) -> Result<TrackedPaths, GitRefusal> {
    let arguments = ["--no-optional-locks", "ls-files", "-t", "-s", "-z"];
    let output = output_of(git, folder, &arguments).await?;
    let mut tracked = TrackedPaths::default();
    for record in nul_records(&output.standard_output) {
        let Some((entry, path)) = split_at_tab(record) else {
            continue;
        };
        let mut fields = entry.split(|byte| *byte == b' ');
        let (tag, mode) = (fields.next(), fields.next());
        let path = String::from_utf8_lossy(path).into_owned();
        // An unmerged path is listed once per stage.
        if tracked.paths.last() == Some(&path) {
            continue;
        }
        if tracked.paths.len() == TRACKED_PATH_LIMIT {
            tracked.is_capped = true;
            break;
        }
        if mode == Some(GITLINK_MODE) {
            tracked.submodules.push(path.clone());
        }
        if tag == Some(SKIP_WORKTREE_TAG) {
            tracked.not_checked_out.push(path.clone());
        }
        tracked.paths.push(path);
    }
    Ok(tracked)
}

/// Whether a sparse checkout is why `path` is not on disk; `false` too where git could not say.
pub async fn is_left_off_disk(git: &Path, folder: &Path, path: &str) -> bool {
    let arguments = [
        "--no-optional-locks",
        "--literal-pathspecs",
        "ls-files",
        "-t",
        "-z",
        "--",
        path,
    ];
    let listed = output_of(git, folder, &arguments).await;
    listed.is_ok_and(|output| {
        let mut records = nul_records(&output.standard_output);
        records.any(|it| it.split(|byte| *byte == b' ').next() == Some(SKIP_WORKTREE_TAG))
    })
}

/// What git ignores, a folder it ignores whole as one entry.
async fn ignored_entries(git: &Path, folder: &Path) -> Vec<String> {
    let arguments = [
        "--no-optional-locks",
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
        "-z",
    ];
    let Ok(output) = output_of(git, folder, &arguments).await else {
        return Vec::new();
    };
    nul_records(&output.standard_output)
        .take(IGNORED_ENTRY_LIMIT)
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

/// The commit to count from, `None` being `HEAD`, and what the footer says of
/// it.
async fn changes_base(
    git: &Path,
    folder: &Path,
    since: &ChangesSince,
) -> Result<(Option<String>, ListedComparison), GitRefusal> {
    let ChangesSince::BranchedFrom(base) = since else {
        return Ok((None, ListedComparison::Head));
    };
    let merge_base = merge_base(git, folder, base).await?;
    Ok((merge_base.clone(), ListedComparison::Branch { merge_base }))
}
