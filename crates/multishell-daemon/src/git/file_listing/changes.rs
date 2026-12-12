//! Each changed path with what happened to it and its lines, from one
//! `diff-index --raw --numstat` pass and the new files. See
//! Docs/design/files/modified-and-branch.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::model::settings::DiffAlgorithm;
use serde::{Deserialize, Serialize};

use super::super::status::{FileLines, count_untracked_lines, numstat_record};
use super::super::{lines, output_of, run};

/// What a change did to its path, which picks its letter and colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Deleted,
    Modified,
}

impl ChangeKind {
    /// One path listed twice, taken out of the index and left on disk, is the
    /// new file it is.
    pub fn combined(self, other: ChangeKind) -> ChangeKind {
        if self == ChangeKind::Added || other == ChangeKind::Added {
            ChangeKind::Added
        } else {
            other
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    pub kind: ChangeKind,
    pub lines: FileLines,
}

/// Tracked changes against `base` (`None` is `HEAD`, `cached` the index), then
/// new files as added; a failed diff lists the new files alone.
pub(super) async fn changes_against(
    git: &Path,
    folder: &Path,
    base: Option<&str>,
    cached: bool,
    algorithm: DiffAlgorithm,
    untracked: &[String],
    counts_untracked_lines: bool,
) -> Vec<FileChange> {
    let mut changes = match base_or_empty_tree(git, folder, base).await {
        Some(base) => tracked_changes(git, folder, &base, cached, algorithm).await,
        None => Vec::new(),
    };
    let untracked_lines = match counts_untracked_lines {
        true => {
            let paths: Vec<PathBuf> = untracked.iter().map(PathBuf::from).collect();
            let folder = folder.to_path_buf();
            tokio::task::spawn_blocking(move || count_untracked_lines(&paths, &folder, None))
                .await
                .unwrap_or_default()
        }
        false => Vec::new(),
    };
    changes.extend(untracked.iter().enumerate().map(|(index, path)| {
        FileChange {
            path: path.clone(),
            kind: ChangeKind::Added,
            lines: untracked_lines
                .get(index)
                .copied()
                .unwrap_or(FileLines::NotCounted),
        }
    }));
    changes
}

/// `HEAD`'s empty tree before its first commit, so every tracked file is new.
async fn base_or_empty_tree(git: &Path, folder: &Path, base: Option<&str>) -> Option<String> {
    if let Some(base) = base {
        return Some(base.to_owned());
    }
    let has_commit = run(git, folder, &["rev-parse", "--verify", "--quiet", "HEAD"]).await;
    if has_commit.is_ok_and(|output| output.succeeded()) {
        return Some("HEAD".to_owned());
    }
    let empty = output_of(git, folder, &["hash-object", "-t", "tree", "/dev/null"]).await;
    lines(&empty.ok()?.standard_output).into_iter().next()
}

async fn tracked_changes(
    git: &Path,
    folder: &Path,
    base: &str,
    cached: bool,
    algorithm: DiffAlgorithm,
) -> Vec<FileChange> {
    let algorithm = format!("--diff-algorithm={}", algorithm.git_name());
    let mut arguments = vec![
        "--no-optional-locks",
        "diff-index",
        "--raw",
        "--numstat",
        "-z",
        "--no-renames",
        algorithm.as_str(),
    ];
    if cached {
        arguments.push("--cached");
    }
    arguments.extend([base, "--"]);
    match output_of(git, folder, &arguments).await {
        Ok(output) => parse_raw_numstat(&output.standard_output),
        Err(_) => Vec::new(),
    }
}

/// Raw records then numstat's. Numstat says which paths changed, as a file whose
/// stat alone moved gets a raw record and no count; the raw records say how.
pub(super) fn parse_raw_numstat(output: &[u8]) -> Vec<FileChange> {
    let mut kinds: HashMap<String, u8> = HashMap::new();
    let mut unmerged: Vec<String> = Vec::new();
    let mut counted: Vec<(String, FileLines)> = Vec::new();
    let mut fields = output.split(|byte| *byte == 0).filter(|it| !it.is_empty());
    while let Some(field) = fields.next() {
        if let Some(header) = field.strip_prefix(b":") {
            let Some(path) = fields.next() else { break };
            let path = String::from_utf8_lossy(path).into_owned();
            let letter = header.last().copied().unwrap_or(b'M');
            if letter == b'U' {
                unmerged.push(path.clone());
            }
            kinds.insert(path, letter);
        } else if let Some(record) = numstat_record(field) {
            counted.push(record);
        }
    }
    let mut changes: Vec<FileChange> = counted
        .into_iter()
        .filter(|(path, _)| !unmerged.contains(path))
        .map(|(path, lines)| {
            let kind = match kinds.get(&path) {
                Some(b'A') => ChangeKind::Added,
                Some(b'D') => ChangeKind::Deleted,
                _ => ChangeKind::Modified,
            };
            FileChange { path, kind, lines }
        })
        .collect();
    changes.extend(unmerged.into_iter().map(|path| FileChange {
        path,
        kind: ChangeKind::Modified,
        lines: FileLines::NotCounted,
    }));
    changes
}
