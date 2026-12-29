//! What each host's daemon hears change in the worktrees it watches, passed
//! to the file tabs whose files it touches.

use std::borrow::Cow;
use std::path::Path;

use gpui::{App, AppContext, Entity, EventEmitter, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::path_id::path_as_id;

use super::path_words::path_inside;

/// One batch of changes in a worktree; `paths` `None` where any file's diff may have moved.
#[derive(Clone, Debug)]
pub(crate) struct FilesChanged {
    pub(crate) worktree: WorktreeId,
    pub(crate) paths: Option<Vec<String>>,
}

impl FilesChanged {
    pub(crate) fn new(worktree: WorktreeId, paths: Option<Vec<String>>) -> FilesChanged {
        let in_one_spelling = |paths: Vec<String>| -> Vec<String> {
            let paths = paths.iter().map(|path| one_spelling(path).into_owned());
            paths.collect()
        };
        FilesChanged {
            worktree,
            paths: paths.map(in_one_spelling),
        }
    }

    /// The file itself, or a folder above it: a folder moved or deleted is
    /// heard only there, and an empty path is the whole worktree.
    pub(crate) fn touches(&self, worktree: &WorktreeId, path: &str) -> bool {
        if self.worktree != *worktree {
            return false;
        }
        let Some(paths) = &self.paths else {
            return true;
        };
        let path = &*one_spelling(path);
        paths
            .iter()
            .any(|changed| changed == path || path_inside(changed, path).is_some())
    }

    /// The folder itself, one above it, or anything inside it.
    pub(crate) fn touches_any_file_in(&self, worktree: &WorktreeId, folder: &str) -> bool {
        if self.touches(worktree, folder) {
            return true;
        }
        let folder = &*one_spelling(folder);
        let mut told = self.paths.iter().flatten();
        self.worktree == *worktree
            && !folder.is_empty()
            && told.any(|changed| path_inside(folder, changed).is_some())
    }
}

/// A Mac tells names composed and decomposed apart in text alone: git prints one, the disk may
/// hold the other, and a path the panel puts together can be part each.
pub(crate) fn one_spelling(path: &str) -> Cow<'_, str> {
    if path.is_ascii() {
        return Cow::Borrowed(path);
    }
    Cow::Owned(path_as_id(Path::new(path)).to_string_lossy().into_owned())
}

pub(crate) struct FileChanges;

impl EventEmitter<FilesChanged> for FileChanges {}

struct FileChangesHub(Entity<FileChanges>);

impl Global for FileChangesHub {}

/// The one entity everything that shows files subscribes to.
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

    use super::*;

    fn change(paths: Option<&[&str]>) -> FilesChanged {
        let paths = paths.map(|paths| paths.iter().map(|path| (*path).to_owned()).collect());
        FilesChanged::new(WorktreeId::new("/code/app"), paths)
    }

    #[test]
    fn a_change_touches_its_own_file_and_every_file_under_a_folder_named() {
        let worktree = WorktreeId::new("/code/app");

        assert!(change(Some(&["src/main.rs"])).touches(&worktree, "src/main.rs"));
        assert!(change(Some(&["src"])).touches(&worktree, "src/main.rs"));
        assert!(change(Some(&[""])).touches(&worktree, "src/main.rs"));
        assert!(change(None).touches(&worktree, "src/main.rs"));
    }

    #[test]
    fn a_change_inside_a_folder_touches_a_file_in_it_and_one_beside_it_does_not() {
        let worktree = WorktreeId::new("/code/app");
        let touches = |path: &str| change(Some(&[path])).touches_any_file_in(&worktree, "libs/sub");

        for inside in ["libs/sub/src/a.rs", "libs/sub", "libs", ""] {
            assert!(touches(inside), "{inside}");
        }
        for beside in ["libs/sub2/a.rs", "libs/a.rs", "src"] {
            assert!(!touches(beside), "{beside}");
        }
        let elsewhere = WorktreeId::new("/code/other");
        assert!(!change(Some(&["libs/sub/a"])).touches_any_file_in(&elsewhere, "libs/sub"));
    }

    #[test]
    fn a_change_to_one_file_does_not_touch_the_worktrees_top_as_a_folder() {
        let worktree = WorktreeId::new("/code/app");

        assert!(!change(Some(&["a.rs"])).touches_any_file_in(&worktree, ""));
        assert!(change(Some(&[""])).touches_any_file_in(&worktree, ""));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_file_spelled_partly_by_git_and_partly_by_the_disk_is_touched_on_a_mac() {
        let worktree = WorktreeId::new("/code/app");
        let (from_git, from_disk) = ("caf\u{e9}", "nai\u{308}ve");
        let told = ["cafe\u{301}/nai\u{308}ve", "caf\u{e9}/na\u{ef}ve"];

        let opened = format!("{from_git}/{from_disk}/a.txt");

        assert!(change(Some(&told)).touches(&worktree, &opened));
    }

    #[test]
    fn a_change_misses_a_sibling_sharing_its_prefix_and_another_worktree() {
        let worktree = WorktreeId::new("/code/app");

        assert!(!change(Some(&["src/main"])).touches(&worktree, "src/main.rs"));
        assert!(!change(Some(&["lib.rs"])).touches(&worktree, "src/main.rs"));
        assert!(!change(None).touches(&WorktreeId::new("/code/other"), "a"));
    }
}
