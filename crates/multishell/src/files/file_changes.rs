//! What each host's daemon hears change in the worktrees it watches, passed
//! to the file tabs whose files it touches.

use gpui::{App, AppContext, Entity, EventEmitter, Global};
use multishell_core::model::worktree::WorktreeId;

/// One batch of changes in a worktree; `paths` `None` where any file's diff may have moved.
#[derive(Clone, Debug)]
pub(crate) struct FilesChanged {
    pub(crate) worktree: WorktreeId,
    pub(crate) paths: Option<Vec<String>>,
}

impl FilesChanged {
    /// The file itself, or a folder above it: a folder moved or deleted is
    /// heard only there, and an empty path is the whole worktree.
    pub(crate) fn touches(&self, worktree: &WorktreeId, path: &str) -> bool {
        if self.worktree != *worktree {
            return false;
        }
        let Some(paths) = &self.paths else {
            return true;
        };
        paths.iter().any(|changed| {
            changed.is_empty()
                || changed == path
                || path
                    .strip_prefix(changed.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

pub(crate) struct FileChanges;

impl EventEmitter<FilesChanged> for FileChanges {}

struct FileChangesHub(Entity<FileChanges>);

impl Global for FileChangesHub {}

/// The one entity file tabs subscribe to.
pub(crate) fn file_changes(cx: &mut App) -> Entity<FileChanges> {
    if let Some(hub) = cx.try_global::<FileChangesHub>() {
        return hub.0.clone();
    }
    let entity = cx.new(|_| FileChanges);
    cx.set_global(FileChangesHub(entity.clone()));
    entity
}

pub(crate) fn hear_files_changed(change: FilesChanged, cx: &mut App) {
    let hub = file_changes(cx);
    hub.update(cx, |_, cx| cx.emit(change));
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn change(paths: Option<&[&str]>) -> FilesChanged {
        FilesChanged {
            worktree: PathBuf::from("/code/app"),
            paths: paths.map(|paths| paths.iter().map(|path| (*path).to_owned()).collect()),
        }
    }

    #[test]
    fn a_change_touches_its_own_file_and_every_file_under_a_folder_named() {
        let worktree = PathBuf::from("/code/app");

        assert!(change(Some(&["src/main.rs"])).touches(&worktree, "src/main.rs"));
        assert!(change(Some(&["src"])).touches(&worktree, "src/main.rs"));
        assert!(change(Some(&[""])).touches(&worktree, "src/main.rs"));
        assert!(change(None).touches(&worktree, "src/main.rs"));
    }

    #[test]
    fn a_change_misses_a_sibling_sharing_its_prefix_and_another_worktree() {
        let worktree = PathBuf::from("/code/app");

        assert!(!change(Some(&["src/main"])).touches(&worktree, "src/main.rs"));
        assert!(!change(Some(&["lib.rs"])).touches(&worktree, "src/main.rs"));
        assert!(!change(None).touches(&PathBuf::from("/code/other"), "a"));
    }
}
