//! Each changed path once, as the rows mark it and the footer counts it.

use std::collections::BTreeMap;

use multishell_daemon::{ChangeKind, FileChange, FileLines};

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
    /// A path listed twice, removed from the index and left on disk, keeps
    /// the new file's kind and lines whichever comes first.
    pub(crate) fn new(changes: &[FileChange]) -> FileTreeChanges {
        let mut by_path: BTreeMap<String, PathChange> = BTreeMap::new();
        let mut repositories = Vec::new();
        for change in changes {
            let path = match change.path.strip_suffix('/') {
                Some(folder) => {
                    repositories.push(folder.to_owned());
                    folder
                }
                None => change.path.as_str(),
            };
            let incoming = PathChange {
                kind: change.kind,
                lines: change.lines,
            };
            by_path
                .entry(path.to_owned())
                .and_modify(|known| {
                    let kind = known.kind.combined(incoming.kind);
                    if kind == incoming.kind {
                        *known = incoming;
                    }
                    known.kind = kind;
                })
                .or_insert(incoming);
        }
        FileTreeChanges {
            by_path,
            repositories,
        }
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
    pub(crate) fn folders_holding_changes(&self) -> std::collections::BTreeSet<String> {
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
