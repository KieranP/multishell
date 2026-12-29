//! The paths a page's tree is built from, and whether another listing holds the same ones.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use multishell_git::{FileListing, FolderContents};

use super::FilesPage;

/// Shared with the panel, as a large tree is built off its thread.
pub(crate) struct ListedPaths {
    pub(crate) page: FilesPage,
    pub(crate) listing: Arc<FileListing>,
    /// Each ignored folder read from disk as it opened.
    pub(crate) read_ignored_folders: HashMap<String, Arc<FolderContents>>,
    /// Each submodule or nested clone read as it opened, by its folder.
    pub(crate) read_repositories: HashMap<String, Arc<FileListing>>,
}

/// One path put in the tree, and what it is.
pub(super) struct Entry {
    pub(super) path: String,
    pub(super) is_folder: bool,
    pub(super) is_repository: bool,
    pub(super) is_ignored: bool,
    pub(super) is_off_disk: bool,
}

impl Entry {
    fn file(path: String) -> Entry {
        Entry {
            path,
            is_folder: false,
            is_repository: false,
            is_ignored: false,
            is_off_disk: false,
        }
    }

    fn ignored(path: String, is_folder: bool) -> Entry {
        Entry {
            is_folder,
            is_ignored: true,
            ..Entry::file(path)
        }
    }
}

impl ListedPaths {
    pub(crate) fn count(&self) -> usize {
        let changed = self.listing.changes.len();
        if self.page == FilesPage::Changes {
            return changed;
        }
        let listed = |it: &FileListing| it.tracked.len() + it.untracked.len() + it.ignored.len();
        let in_repositories = self.read_repositories.values();
        let in_folders = self.read_ignored_folders.values();
        changed
            + listed(&self.listing)
            + in_repositories.map(|it| listed(it)).sum::<usize>()
            + in_folders.map(|it| it.entries.len()).sum::<usize>()
    }

    pub(super) fn entries(&self) -> Vec<Entry> {
        if self.page == FilesPage::Changes {
            return changed_entries(&self.listing);
        }
        let mut entries = Vec::with_capacity(self.count());
        add_listing("", &self.listing, self.page, &mut entries);
        for (folder, read) in &self.read_repositories {
            add_listing(&format!("{folder}/"), read, self.page, &mut entries);
        }
        for path in &self.listing.ignored {
            entries.push(match path.strip_suffix('/') {
                Some(folder) => Entry::ignored(folder.to_owned(), true),
                None => Entry::ignored(path.clone(), false),
            });
        }
        for (folder, read) in &self.read_ignored_folders {
            let inside = read.entries.iter();
            entries.extend(
                inside.map(|it| Entry::ignored(format!("{folder}/{}", it.name), it.is_folder)),
            );
        }
        entries
    }
}

pub(super) fn changed_entries(listing: &FileListing) -> Vec<Entry> {
    let mut entries = Vec::with_capacity(listing.changes.len());
    add_listing("", listing, FilesPage::Changes, &mut entries);
    entries
}

/// `listing`'s changes, and on Files its other paths, each after `prefix`.
fn add_listing(prefix: &str, listing: &FileListing, page: FilesPage, entries: &mut Vec<Entry>) {
    let submodules: HashSet<&str> = strs(&listing.submodules).collect();
    let off_disk: HashSet<&str> = strs(&listing.not_checked_out).collect();
    let entry = |listed: &str| {
        // A nested clone ends in a slash.
        let path = listed.strip_suffix('/').unwrap_or(listed);
        let is_repository = path.len() < listed.len() || submodules.contains(path);
        Entry {
            is_folder: is_repository,
            is_repository,
            is_off_disk: off_disk.contains(path),
            ..Entry::file(format!("{prefix}{path}"))
        }
    };
    entries.extend(listing.changes.iter().map(|it| entry(&it.path)));
    if page == FilesPage::Files {
        entries.extend(strs(&listing.tracked).map(entry));
        entries.extend(strs(&listing.untracked).map(entry));
    }
}

fn strs(paths: &[String]) -> impl Iterator<Item = &str> {
    paths.iter().map(String::as_str)
}

/// Whether the Files page's tree of one is the other's, whatever each file's change.
pub(crate) fn have_same_paths(before: &FileListing, after: &FileListing) -> bool {
    have_same_repositories_and_gaps(before, after)
        && before.tracked == after.tracked
        && before.untracked == after.untracked
        && before.ignored == after.ignored
        && paths_only_changed(before) == paths_only_changed(after)
}

/// Whether the Changes page's tree of one is the other's.
pub(crate) fn have_same_changed_paths(before: &FileListing, after: &FileListing) -> bool {
    have_same_repositories_and_gaps(before, after) && changed_paths(before) == changed_paths(after)
}

fn have_same_repositories_and_gaps(before: &FileListing, after: &FileListing) -> bool {
    before.submodules == after.submodules && before.not_checked_out == after.not_checked_out
}

fn changed_paths(listing: &FileListing) -> HashSet<&str> {
    listing.changes.iter().map(|it| it.path.as_str()).collect()
}

/// The changes in neither list of files, such as a deletion that is staged. git sorts both
/// lists; a path missed in one that is not costs a build and no more.
fn paths_only_changed(listing: &FileListing) -> HashSet<&str> {
    let is_in = |files: &[String], path: &str| {
        let found = files.binary_search_by(|it| it.as_str().cmp(path));
        found.is_ok()
    };
    let mut changed = changed_paths(listing);
    changed.retain(|path| !is_in(&listing.tracked, path) && !is_in(&listing.untracked, path));
    changed
}

#[cfg(test)]
mod tests {
    use multishell_git::{ChangeKind, FileChange, FileLines};

    use super::*;

    fn listing(tracked: &[&str], changed: &[&str]) -> FileListing {
        let changes = changed.iter().map(|path| FileChange {
            path: (*path).to_owned(),
            kind: ChangeKind::Modified,
            lines: FileLines::NotCounted,
        });
        FileListing {
            tracked: tracked.iter().map(|it| (*it).to_owned()).collect(),
            changes: changes.collect(),
            ..FileListing::default()
        }
    }

    #[test]
    fn an_edit_of_a_listed_file_moves_the_changes_tree_and_not_the_files_tree() {
        let clean = listing(&["a.rs", "b.rs"], &[]);
        let edited = listing(&["a.rs", "b.rs"], &["b.rs"]);

        assert!(have_same_paths(&clean, &edited));
        assert!(have_same_paths(&edited, &clean));
        assert!(!have_same_changed_paths(&clean, &edited));
    }

    #[test]
    fn a_change_listed_nowhere_else_moves_both_trees_as_it_comes_and_goes() {
        let committed = listing(&["a.rs"], &[]);
        let deleted = listing(&["a.rs"], &["gone.rs"]);

        assert!(!have_same_paths(&committed, &deleted));
        assert!(!have_same_paths(&deleted, &committed));
        assert!(!have_same_changed_paths(&deleted, &committed));
    }

    #[test]
    fn new_counts_and_kinds_move_neither_tree() {
        let before = listing(&["a.rs"], &["a.rs"]);
        let mut after = before.clone();
        after.changes[0].kind = ChangeKind::Deleted;
        after.changes[0].lines = FileLines::Counted {
            insertions: 0,
            deletions: 9,
        };

        assert!(have_same_paths(&before, &after));
        assert!(have_same_changed_paths(&before, &after));
    }

    #[test]
    fn a_file_a_sparse_checkout_takes_off_disk_moves_both_trees() {
        let before = listing(&["a.rs"], &["a.rs"]);
        let after = FileListing {
            not_checked_out: vec!["a.rs".to_owned()],
            ..before.clone()
        };

        assert!(!have_same_paths(&before, &after));
        assert!(!have_same_changed_paths(&before, &after));
    }
}
