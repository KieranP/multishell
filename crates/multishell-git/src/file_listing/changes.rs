//! Each changed path with what happened to it and its lines, from `git status` or a diff against a
//! base, and the new files. See docs/design/files/modified-and-branch.md.

use crate::diff_algorithm::algorithm_option;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::model::settings::DiffAlgorithm;

use crate::blocking_work::on_blocking_thread;
use crate::file_change::{ChangeKind, FileChange, FileLines};
use crate::output_text::nul_records;
use crate::status::{
    StatusCounting, UntrackedLineMemo, count_untracked_lines, numstat_record,
    tracked_changes_by_status,
};
use crate::{GitRefusal, output_of};

/// Against `base`, `None` being `HEAD`, since which `git status` names the paths, as it does for
/// the badge. A failed diff against a base fails the read.
pub(super) async fn tracked_changes_since(
    git: &Path,
    folder: &Path,
    base: Option<&str>,
    counting: StatusCounting,
) -> Result<Vec<FileChange>, GitRefusal> {
    match base {
        Some(base) => tracked_changes_by_diff(git, folder, base, counting.algorithm).await,
        None => tracked_changes_by_status(git, folder, counting).await,
    }
}

/// Each new file as a change, with its lines.
pub(super) async fn new_file_changes(
    folder: &Path,
    untracked: &[PathBuf],
    memo: &UntrackedLineMemo,
) -> Vec<FileChange> {
    let paths = untracked.to_vec();
    let folder = folder.to_path_buf();
    let memo = memo.clone();
    let untracked_lines = on_blocking_thread(move || count_untracked_lines(&paths, &folder, &memo))
        .await
        .unwrap_or_default();
    let changes = untracked
        .iter()
        .enumerate()
        .map(|(index, path)| FileChange {
            path: path.to_string_lossy().into_owned(),
            kind: ChangeKind::Added,
            lines: untracked_lines
                .get(index)
                .copied()
                .unwrap_or(FileLines::NotCounted),
        });
    changes.collect()
}

async fn tracked_changes_by_diff(
    git: &Path,
    folder: &Path,
    base: &str,
    algorithm: DiffAlgorithm,
) -> Result<Vec<FileChange>, GitRefusal> {
    let algorithm = algorithm_option(algorithm);
    let arguments = [
        "--no-optional-locks",
        "diff-index",
        "--raw",
        "--numstat",
        "-z",
        "--no-renames",
        algorithm.as_str(),
        base,
        "--",
    ];
    let output = output_of(git, folder, &arguments).await?;
    Ok(parse_raw_numstat(&output.standard_output))
}

/// Raw records then numstat's. Numstat says which paths changed, as a file whose
/// stat alone moved gets a raw record and no count; the raw records say how.
pub(super) fn parse_raw_numstat(output: &[u8]) -> Vec<FileChange> {
    let mut kinds: HashMap<String, u8> = HashMap::new();
    let mut unmerged: Vec<String> = Vec::new();
    let mut counted: Vec<(String, FileLines)> = Vec::new();
    let mut fields = nul_records(output);
    while let Some(field) = fields.next() {
        if let Some(header) = field.strip_prefix(b":") {
            let Some(path) = fields.next() else { break };
            let path = String::from_utf8_lossy(path).into_owned();
            let letter = header.last().copied().unwrap_or(b'M');
            if letter == b'U' {
                unmerged.push(path.clone());
                kinds.insert(path, letter);
            } else {
                kinds.entry(path).or_insert(letter);
            }
        } else if let Some(record) = numstat_record(field) {
            counted.push(record);
        }
    }
    let mut changes: Vec<FileChange> = counted
        .into_iter()
        .filter_map(|(path, lines)| {
            let kind = match kinds.get(&path) {
                Some(b'U') => return None,
                Some(b'A') => ChangeKind::Added,
                Some(b'D') => ChangeKind::Deleted,
                _ => ChangeKind::Modified,
            };
            Some(FileChange { path, kind, lines })
        })
        .collect();
    changes.extend(unmerged.into_iter().map(|path| FileChange {
        path,
        kind: ChangeKind::Modified,
        lines: FileLines::NotCounted,
    }));
    changes
}
