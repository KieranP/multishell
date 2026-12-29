//! What moves as a worktree's files do, so a list of them is read again only
//! for a change it would show. See docs/design/files/panel.md.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::porcelain::file_records;
use crate::DefaultBranch;
use crate::blocking_work::on_blocking_thread;
use crate::file_change::FileLines;

/// Compared only with another from the same daemon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileMarks {
    /// Moves as a changed path, its lines or `HEAD` does.
    pub listing: u64,
    /// Moves as a changed file is written, its lines unmoved too, and as the
    /// base does once `counted_from` it.
    pub contents: u64,
}

impl FileMarks {
    /// With the base told of, which moves without any file of the worktree.
    #[must_use]
    pub fn counted_from(self, base: Option<&DefaultBranch>) -> FileMarks {
        let mut hasher = DefaultHasher::new();
        let base = base.map(|base| (&base.full_name, &base.tip));
        (self.contents, base).hash(&mut hasher);
        FileMarks {
            contents: hasher.finish(),
            ..self
        }
    }
}

/// `new_files` is every one `ls-files` prints, which status gives as folders.
pub(super) fn listing_mark(status_output: &[u8], lines: &[FileLines], new_files: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for record in file_records(status_output) {
        record.hash(&mut hasher);
    }
    (lines, new_files).hash(&mut hasher);
    hasher.finish()
}

pub(super) async fn contents_mark(changed: Vec<PathBuf>) -> u64 {
    let mut hasher = DefaultHasher::new();
    if !changed.is_empty() {
        let stamps = on_blocking_thread(move || stamps_of(&changed)).await;
        stamps.unwrap_or_default().hash(&mut hasher);
    }
    hasher.finish()
}

type Stamp = (u64, Option<SystemTime>);

fn stamps_of(files: &[PathBuf]) -> Vec<Option<Stamp>> {
    let stamp = |file| {
        let metadata = std::fs::symlink_metadata(file).ok()?;
        Some((metadata.len(), metadata.modified().ok()))
    };
    files.iter().map(stamp).collect()
}
