//! Each changed path once, as the rows mark it and the footer counts it.

use std::collections::BTreeMap;

use multishell_git::{ChangeKind, FileChange, FileLines};

/// A path's change: what happened to it and its lines, where counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PathChange {
    pub(crate) kind: ChangeKind,
    pub(crate) lines: FileLines,
}

/// By path, a folder git lists with its slash without it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileTreeChanges {
    by_path: BTreeMap<String, PathChange>,
    /// Paths git lists with a slash: a repository nested in the worktree.
    repositories: Vec<String>,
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
    pub(crate) fn add(&mut self, path: &str, change: &FileChange) {
        let path = match path.strip_suffix('/') {
            Some(folder) => {
                self.repositories.push(folder.to_owned());
                folder
            }
            None => path,
        };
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

    /// In path order.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.by_path.keys().map(String::as_str)
    }

    pub(crate) fn is_repository(&self, path: &str) -> bool {
        self.repositories.iter().any(|it| it == path)
    }

    pub(crate) fn count(&self) -> usize {
        self.by_path.len()
    }

    /// Every counted line, insertions then deletions.
    pub(crate) fn line_totals(&self) -> (usize, usize) {
        self.by_path
            .values()
            .fold((0, 0), |(insertions, deletions), change| {
                match change.lines {
                    FileLines::Counted {
                        insertions: more,
                        deletions: fewer,
                    } => (insertions + more, deletions + fewer),
                    FileLines::NotCounted | FileLines::Unscored => (insertions, deletions),
                }
            })
    }

    /// Every folder above a change, a folder listed with its slash holding
    /// none of its own.
    pub(super) fn folders_holding_changes(&self) -> std::collections::BTreeSet<String> {
        let mut folders = std::collections::BTreeSet::new();
        for path in self.by_path.keys() {
            let mut end = path.len();
            while let Some(slash) = path[..end].rfind('/') {
                folders.insert(path[..slash].to_owned());
                end = slash;
            }
        }
        folders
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
