//! One changed file: what happened to it, and its lines.

use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileLines {
    Counted {
        insertions: usize,
        deletions: usize,
    },
    /// In neither the lines nor `~N`: unmerged, or past the untracked caps.
    NotCounted,
    /// No line to show, counted in `~N`: binary, mode-only, too big to read.
    Unscored,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_both_removed_from_the_index_and_left_on_disk_reads_as_added() {
        assert_eq!(
            ChangeKind::Deleted.combined(ChangeKind::Added),
            ChangeKind::Added
        );
        assert_eq!(
            ChangeKind::Added.combined(ChangeKind::Deleted),
            ChangeKind::Added
        );
        assert_eq!(
            ChangeKind::Modified.combined(ChangeKind::Deleted),
            ChangeKind::Deleted
        );
    }
}
