//! Each changed path once, as the rows mark it and the footer counts it.

use std::collections::{BTreeMap, BTreeSet};

use multishell_git::{ChangeKind, FileChange, FileLines};

use super::{counted, folder_and_those_above};
use crate::git_state::line_counts::LineCounts;

/// A path's change: what happened to it and its lines, where counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PathChange {
    pub(super) kind: ChangeKind,
    pub(super) lines: FileLines,
}

/// By path, a folder git lists with its slash without it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileTreeChanges {
    by_path: BTreeMap<String, PathChange>,
    folders_holding_changes: BTreeSet<String>,
}

impl FileTreeChanges {
    pub(crate) fn new(changes: &[FileChange]) -> FileTreeChanges {
        let mut tree = FileTreeChanges::default();
        for change in changes {
            tree.add(&change.path, change);
        }
        tree
    }

    /// At `path`. One listed twice, removed from the index and left on disk,
    /// is a new file counting both its entries' lines.
    pub(super) fn add(&mut self, path: &str, change: &FileChange) {
        let path = path.strip_suffix('/').unwrap_or(path);
        self.note_folders_above(path);
        let incoming = PathChange {
            kind: change.kind,
            lines: change.lines,
        };
        self.by_path
            .entry(path.to_owned())
            .and_modify(|known| {
                known.kind = known.kind.combined(incoming.kind);
                known.lines = summed(known.lines, incoming.lines);
            })
            .or_insert(incoming);
    }

    pub(crate) fn get(&self, path: &str) -> Option<PathChange> {
        self.by_path.get(path).copied()
    }

    pub(crate) fn count(&self) -> usize {
        self.by_path.len()
    }

    pub(crate) fn line_totals(&self) -> LineCounts {
        let counts = self.by_path.values();
        counts.filter_map(|change| counted(change.lines)).sum()
    }

    /// Every folder above a change, a folder listed with its slash holding
    /// none of its own.
    pub(super) fn folders_holding_changes(&self) -> &BTreeSet<String> {
        &self.folders_holding_changes
    }

    /// Up to the first folder known, those above it being known with it.
    fn note_folders_above(&mut self, path: &str) {
        let Some((folder, _)) = path.rsplit_once('/') else {
            return;
        };
        for folder in folder_and_those_above(folder) {
            if !self.folders_holding_changes.insert(folder.to_owned()) {
                break;
            }
        }
    }
}

/// An entry with no count adds nothing to the other's.
fn summed(known: FileLines, incoming: FileLines) -> FileLines {
    match (known, incoming) {
        (
            FileLines::Counted {
                insertions,
                deletions,
            },
            FileLines::Counted {
                insertions: more,
                deletions: fewer,
            },
        ) => FileLines::Counted {
            insertions: insertions + more,
            deletions: deletions + fewer,
        },
        (FileLines::Counted { .. }, _) => known,
        _ => incoming,
    }
}
