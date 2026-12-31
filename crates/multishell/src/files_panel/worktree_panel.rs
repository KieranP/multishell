//! What the Files panel keeps of each worktree for the run: its last listing,
//! what has been opened and filtered, and its search.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui::Task;
use multishell_git::{ChangesSince, FileListing, FileListingOrder, FolderContents};

use super::file_tree::{FileTreeChanges, FileTreeRow, IgnoredRoots, folder_and_those_above};
use super::followed_folders::FollowedFolders;
use super::kept_tree::KeptTree;
use super::panel_page::PanelPage;
use super::search_state::SearchState;
use crate::files::{ReadPace, path_inside};

/// What a listing was read for: a change to any of it reads the listing again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListingKey {
    pub(crate) order: FileListingOrder,
    /// Both `None` until git has read the worktree's status.
    pub(super) listing_mark: Option<u64>,
    /// `None` too where the changes count from `HEAD`, which the listing's
    /// mark follows on its own.
    pub(super) contents_mark: Option<u64>,
}

pub(super) struct LandedListing {
    pub(super) files: Arc<FileListing>,
    pub(super) ignored_roots: IgnoredRoots,
    pub(super) changes: FileTreeChanges,
    /// What its changes were counted from.
    pub(super) since: ChangesSince,
}

impl LandedListing {
    pub(super) fn new(files: FileListing, since: ChangesSince) -> LandedListing {
        LandedListing {
            ignored_roots: IgnoredRoots::of(&files),
            changes: FileTreeChanges::new(&files.changes),
            files: Arc::new(files),
            since,
        }
    }
}

/// Rows built for a page whose changes count from `since`.
pub(super) struct BuiltRows {
    pub(super) page: PanelPage,
    pub(super) since: Option<ChangesSince>,
    pub(super) rows: Rc<Vec<FileTreeRow>>,
}

#[derive(Default)]
pub(super) struct WorktreePanel {
    pub(super) listing: Option<LandedListing>,
    /// What the last read was to count from, where it failed; the listing
    /// before it is kept.
    pub(super) failed_since: Option<ChangesSince>,
    /// The key of the read under way or last ended, one that failed too.
    pub(super) listed_key: Option<ListingKey>,
    /// The read under way, or the pause before one. Dropping it drops the read's answer.
    pub(super) reading: Option<Task<()>>,
    pub(super) list_pace: ReadPace,
    pub(super) expanded: HashSet<String>,
    pub(super) collapsed: HashSet<String>,
    pub(super) filter: String,
    pub(super) ignored_folders: FollowedFolders<FolderContents>,
    /// Where each open folder that is a link last led, kept while what it leads to is gone.
    pub(super) linked_folders: HashMap<String, String>,
    /// Each opened submodule or nested clone, listed as a repository of its own.
    pub(super) repositories: FollowedFolders<FileListing>,
    /// What they were listed with as the worktree's own files last were.
    pub(super) repositories_order: Option<FileListingOrder>,
    pub(super) files_tree: KeptTree,
    pub(super) changes_tree: KeptTree,
    /// Built from the rest, and dropped when any of it changes.
    pub(super) built_rows: Option<BuiltRows>,
    pub(super) search: SearchState,
    #[cfg(test)]
    pub(super) open_folder_searches: std::cell::Cell<usize>,
}

impl WorktreePanel {
    /// Whether a read for `key` is under way or landed, and none failed since the last landed.
    pub(super) fn has_read(&self, key: &ListingKey) -> bool {
        self.failed_since.is_none() && self.listed_key.as_ref() == Some(key)
    }

    /// Whether its listing is what a read for `key` would land. Without git's
    /// mark nothing says that the files have not moved since.
    pub(super) fn answers(&self, key: &ListingKey) -> bool {
        self.reading.is_none() && key.listing_mark.is_some() && self.has_read(key)
    }

    /// A large worktree's listing and rows hold tens of megabytes, so only the one in
    /// view keeps them, while a page lists them; what was opened and filtered stays.
    pub(super) fn forget_listing(&mut self) {
        self.listing = None;
        self.failed_since = None;
        self.listed_key = None;
        self.reading = None;
        self.ignored_folders.forget();
        self.linked_folders.clear();
        self.repositories.forget();
        self.repositories_order = None;
        self.files_tree = KeptTree::default();
        self.changes_tree = KeptTree::default();
        self.built_rows = None;
        self.search.forget_rows();
    }

    /// The open ignored folders with none shut above them that git ignores too. A plain folder
    /// shut above one hides its files until that opens or a filter finds them.
    pub(super) fn followed_ignored_folders(&self) -> Vec<String> {
        #[cfg(test)]
        self.open_folder_searches
            .set(self.open_folder_searches.get() + 1);
        let Some(LandedListing { ignored_roots, .. }) = &self.listing else {
            return Vec::new();
        };
        let mut followed = ignored_roots.opened_folders(&self.expanded);
        followed.retain(|it| ignored_roots.is_open_from_its_root(it, &self.expanded));
        followed
    }

    /// The open repositories read or being read with none shut around them, whose opening reads
    /// those inside again.
    pub(super) fn followed_repositories(&self) -> Vec<String> {
        let read = &self.repositories.contents;
        let reading = &self.repositories.reads.under_way;
        let is_shut_repository = |folder: &str| {
            (read.contains_key(folder) || reading.contains_key(folder))
                && !self.expanded.contains(folder)
        };
        let mut followed: Vec<String> = read
            .keys()
            .chain(reading.keys())
            .filter(|folder| !folder_and_those_above(folder).any(is_shut_repository))
            .cloned()
            .collect();
        followed.sort();
        followed.dedup();
        followed
    }

    /// What was read inside a folder that has gone goes with it. `false` where nothing moved.
    pub(super) fn take_folder_contents(
        &mut self,
        folder: String,
        contents: FolderContents,
    ) -> bool {
        match &contents.linked_path {
            Some(linked) => {
                self.linked_folders.insert(folder.clone(), linked.clone());
            }
            None if contents.entries.is_empty() => {}
            None => {
                self.linked_folders.remove(&folder);
            }
        }
        let read = &mut self.ignored_folders.contents;
        if read.get(&folder).is_some_and(|it| **it == contents) {
            return false;
        }
        read.retain(|path, _| {
            let name = path_inside(&folder, path).and_then(|it| it.split('/').next());
            name.is_none_or(|name| {
                contents
                    .entries
                    .iter()
                    .any(|it| it.is_folder && it.name == name)
            })
        });
        read.insert(folder, Arc::new(contents));
        self.opened_folder_moved();
        true
    }
}

/// The folders `listing` names as repositories of their own, a submodule or a
/// nested clone, under `folder` where the listing is an opened one's.
fn repositories_named_by(
    listing: &FileListing,
    folder: Option<&str>,
) -> impl Iterator<Item = String> {
    let untracked = listing
        .untracked
        .iter()
        .filter_map(|it| it.strip_suffix('/'));
    let named = listing.submodules.iter().map(String::as_str);
    named.chain(untracked).map(move |path| match folder {
        Some(folder) => format!("{folder}/{path}"),
        None => path.to_owned(),
    })
}

/// Those of them that are open.
pub(super) fn opened_repositories(
    expanded: &HashSet<String>,
    listing: &FileListing,
    folder: Option<&str>,
) -> Vec<String> {
    let mut opened: Vec<String> = repositories_named_by(listing, folder)
        .filter(|path| expanded.contains(path))
        .collect();
    opened.sort();
    opened.dedup();
    opened
}

/// Every repository `listing` names, and each that the last read of one of them names in turn.
pub(super) fn listed_repositories(
    listing: &FileListing,
    folder: Option<&str>,
    read: &HashMap<String, Arc<FileListing>>,
) -> HashSet<String> {
    let mut listed = HashSet::new();
    let mut unwalked: Vec<String> = repositories_named_by(listing, folder).collect();
    while let Some(path) = unwalked.pop() {
        if let Some(inside) = read.get(&path) {
            unwalked.extend(repositories_named_by(inside, Some(&path)));
        }
        listed.insert(path);
    }
    listed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_repositories_are_submodules_and_nested_clones_under_their_folder() {
        let listing = FileListing {
            submodules: vec!["vendor".to_owned(), "shut".to_owned()],
            untracked: vec!["clone/".to_owned(), "new.txt".to_owned()],
            ..FileListing::default()
        };
        let expanded: HashSet<String> = ["vendor", "clone", "lib/vendor", "new.txt"]
            .map(str::to_owned)
            .into();

        assert_eq!(
            opened_repositories(&expanded, &listing, None),
            ["clone", "vendor"]
        );
        assert_eq!(
            opened_repositories(&expanded, &listing, Some("lib")),
            ["lib/vendor"]
        );
    }
}
