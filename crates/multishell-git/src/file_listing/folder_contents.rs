//! One level of a folder git ignores whole, read from disk as the panel opens
//! it. See docs/design/files/panel.md.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::IGNORED_ENTRY_LIMIT;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEntry {
    pub name: String,
    pub is_folder: bool,
}

/// One level of a folder, as read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderContents {
    pub entries: Vec<FolderEntry>,
    /// Its own path in the worktree, where the one asked for passes through a link. A change
    /// in it is told by that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_path: Option<String>,
}

/// Paths relative to `worktree`, unordered. A link is a folder only where it
/// leads inside the worktree; a folder reached through one leading out is empty.
pub fn folder_contents(worktree: &Path, folder: &str) -> FolderContents {
    let (Ok(top), Ok(read)) = (
        worktree.canonicalize(),
        worktree.join(folder).canonicalize(),
    ) else {
        return FolderContents::default();
    };
    let Ok(own_path) = read.strip_prefix(&top) else {
        return FolderContents::default();
    };
    let own_path = own_path.to_string_lossy();
    let Ok(entries) = std::fs::read_dir(&read) else {
        return FolderContents::default();
    };
    let entries = entries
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
        .collect();
    FolderContents {
        entries,
        linked_path: (own_path != folder).then(|| own_path.into_owned()),
    }
}
