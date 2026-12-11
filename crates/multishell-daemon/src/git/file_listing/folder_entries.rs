//! One level of a folder git ignores whole, read from disk as the panel opens
//! it. See Docs/design/files/panel.md.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::IGNORED_ENTRY_LIMIT;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEntry {
    pub name: String,
    pub is_folder: bool,
}

/// Paths relative to `worktree`, unordered. A link is a folder only where it
/// leads inside the worktree; a folder reached through one leading out is empty.
pub(crate) fn folder_entries(worktree: &Path, folder: &str) -> Vec<FolderEntry> {
    let (Ok(top), Ok(read)) = (
        worktree.canonicalize(),
        worktree.join(folder).canonicalize(),
    ) else {
        return Vec::new();
    };
    if !read.starts_with(&top) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&read) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .take(IGNORED_ENTRY_LIMIT)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let file_type = entry.file_type().ok()?;
            let is_folder = if file_type.is_symlink() {
                entry
                    .path()
                    .canonicalize()
                    .is_ok_and(|target| target.starts_with(&top) && target.is_dir())
            } else {
                file_type.is_dir()
            };
            Some(FolderEntry { name, is_folder })
        })
        .collect()
}
