//! What the Files panel lists of a worktree: the index's paths, the new and
//! ignored ones, and each change with its lines. See Docs/design/files/panel.md.

mod changes;
mod folder_entries;
#[cfg(test)]
mod tests;

use std::path::Path;

use multishell_core::model::settings::GitStatusIndicator;
use serde::{Deserialize, Serialize};

use super::status::{StatusCounting, untracked_files};
use super::{GitRefusal, lines, output_of, run};
use crate::protocol::SessionExit;
use changes::changes_against;

pub use changes::{ChangeKind, FileChange};
pub use folder_entries::FolderEntry;
pub(crate) use folder_entries::folder_entries;

/// Past this many tracked paths the footer says the list stops.
pub const TRACKED_PATH_LIMIT: usize = 200_000;
/// New files are all counted, and this many listed.
pub const UNTRACKED_PATH_LIMIT: usize = 50_000;
/// What git ignores is listed up to this many entries, with no footer past it.
pub const IGNORED_ENTRY_LIMIT: usize = 50_000;
/// `ls-files -s`'s mode for a submodule's commit.
const GITLINK_MODE: &[u8] = b"160000";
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

/// Reads every list the panel draws. `None` from a step that failed keeps its
/// part empty, but for the index, which the rest stands on.
pub(crate) async fn list_files(
    git: &Path,
    folder: &Path,
    order: &FileListingOrder,
) -> Result<FileListing, GitRefusal> {
    let index = tracked_paths(git, folder).await?;
    let (untracked_count, untracked) =
        match untracked_files(git, folder, UNTRACKED_PATH_LIMIT).await {
            Some((count, paths)) => (count, paths),
            None => (0, Vec::new()),
        };
    let untracked: Vec<String> = untracked
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let ignored = match order.lists_ignored {
        true => ignored_entries(git, folder).await,
        false => Vec::new(),
    };
    let (base, comparison) = changes_base(git, folder, &order.since).await?;
    let cached = order.since == ChangesSince::Head
        && order.counting.indicator == GitStatusIndicator::StagedOnly;
    let counts_untracked_lines = !cached;
    let changes = changes_against(
        git,
        folder,
        base.as_deref(),
        cached,
        order.counting.algorithm,
        &untracked,
        counts_untracked_lines,
    )
    .await;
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
    for record in output.standard_output.split(|byte| *byte == 0) {
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let (entry, path) = (&record[..tab], &record[tab + 1..]);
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
    output
        .standard_output
        .split(|byte| *byte == 0)
        .filter(|it| !it.is_empty())
        .take(IGNORED_ENTRY_LIMIT)
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

/// The commit to count from, `None` being `HEAD`, and what the footer says of
/// it. No commit yet, or none shared, is a verdict; any other failure is not.
async fn changes_base(
    git: &Path,
    folder: &Path,
    since: &ChangesSince,
) -> Result<(Option<String>, ListedComparison), GitRefusal> {
    let ChangesSince::BranchedFrom(base) = since else {
        return Ok((None, ListedComparison::Head));
    };
    let no_shared_history = Ok((None, ListedComparison::Branch { merge_base: None }));
    let has_commit = ["rev-parse", "--verify", "--quiet", "HEAD"];
    let has_commit = run(git, folder, &has_commit)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if !has_commit.succeeded() {
        return no_shared_history;
    }
    let arguments = ["merge-base", "HEAD", base.as_str()];
    let output = run(git, folder, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    let merge_base = lines(&output.standard_output).into_iter().next();
    match (output.exit, merge_base) {
        (SessionExit::Code(0), Some(merge_base)) => Ok((
            Some(merge_base.clone()),
            ListedComparison::Branch {
                merge_base: Some(merge_base),
            },
        )),
        // git's "no merge base" is a quiet exit 1.
        (SessionExit::Code(1), None) if output.standard_error.is_empty() => no_shared_history,
        _ => Err(GitRefusal::of(&output, &arguments)),
    }
}
