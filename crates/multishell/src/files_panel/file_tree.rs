//! The Files panel's rows: a worktree's files as a tree, or its changes, or a
//! filter's matches flat. See docs/design/files/panel.md.

mod changes;
mod ignored_roots;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};

use multishell_core::shared::text::folded_contains;
use multishell_git::{ChangeKind, FileLines, FileListing, FolderContents};

use crate::files::can_name_a_file;
use crate::finder_order::finder_order;

pub(crate) use changes::FileTreeChanges;
pub(crate) use ignored_roots::IgnoredRoots;

/// Which list the rows are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilesPage {
    /// Every file, folders shut until opened.
    Files,
    /// The changes alone, folders open until shut, chains of one folder merged.
    Changes,
}

/// How strongly a row's name is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowEmphasis {
    /// What git ignores, or a name that cannot be opened.
    Faint,
    /// A file with no change.
    Quiet,
    /// A change, or a folder.
    Strong,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileTreeRow {
    /// Relative to the worktree; a merged chain of folders is its last.
    pub(crate) path: String,
    pub(crate) name: String,
    /// Where a filtered file sits; `None` in the tree.
    pub(crate) parent_folder: Option<String>,
    pub(crate) depth: usize,
    pub(crate) is_folder: bool,
    pub(crate) is_expanded: bool,
    /// A submodule or a repository nested in the worktree, which opens on
    /// the Files page alone.
    pub(crate) is_repository: bool,
    pub(crate) change: Option<ChangeKind>,
    pub(crate) lines: Option<(usize, usize)>,
    /// A shut folder holding a change shows a dot.
    pub(crate) shows_change_dot: bool,
    pub(crate) is_ignored: bool,
    /// A name that is not UTF-8 reads with U+FFFD and names no file.
    pub(crate) is_openable: bool,
}

impl FileTreeRow {
    /// Its file's comments to send. A folder takes none, though one that
    /// replaced a file shares its path.
    pub(crate) fn pending_comments(&self, pending: &HashMap<String, usize>) -> usize {
        match self.is_folder {
            true => 0,
            false => pending.get(&self.path).copied().unwrap_or(0),
        }
    }

    /// Lit where it is the file whose tab is in front, `shown`.
    pub(crate) fn is_shown(&self, shown: Option<&str>) -> bool {
        !self.is_folder && shown == Some(self.path.as_str())
    }

    pub(super) fn emphasis(&self) -> RowEmphasis {
        if self.is_ignored || !self.is_openable {
            RowEmphasis::Faint
        } else if self.is_folder || self.change.is_some() {
            RowEmphasis::Strong
        } else {
            RowEmphasis::Quiet
        }
    }
}

/// What the rows are built from: the listing and what the panel has opened.
pub(super) struct TreeInputs<'a> {
    pub(crate) listing: &'a FileListing,
    pub(crate) ignored_roots: &'a IgnoredRoots,
    pub(crate) changes: &'a FileTreeChanges,
    pub(crate) page: FilesPage,
    /// The Files page's open folders.
    pub(crate) expanded: &'a HashSet<String>,
    /// The Changes page's shut folders.
    pub(crate) collapsed: &'a HashSet<String>,
    pub(crate) filter: &'a str,
    /// Each ignored folder read from disk as it opened.
    pub(crate) read_folders: &'a HashMap<String, FolderContents>,
    /// Each submodule or nested clone read as a repository of its own as it
    /// opened, by its folder; one nobody initialised lists empty.
    pub(crate) read_repositories: &'a HashMap<String, FileListing>,
}

impl TreeInputs<'_> {
    fn is_expanded(&self, folder: &str) -> bool {
        match self.page {
            FilesPage::Files => self.expanded.contains(folder),
            FilesPage::Changes => !self.collapsed.contains(folder),
        }
    }
}

#[derive(Default)]
struct Node {
    name: String,
    path: String,
    is_folder: bool,
    is_repository: bool,
    is_ignored: bool,
    children: Vec<Node>,
    by_name: HashMap<(String, bool), usize>,
}

/// One path put in the tree, and what it is.
struct Entry {
    path: String,
    is_folder: bool,
    is_repository: bool,
    is_ignored: bool,
}

impl Entry {
    fn file(path: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            is_folder: false,
            is_repository: false,
            is_ignored: false,
        }
    }

    fn repository(path: &str) -> Entry {
        Entry {
            is_folder: true,
            is_repository: true,
            ..Entry::file(path)
        }
    }

    fn ignored(path: &str, is_folder: bool) -> Entry {
        Entry {
            is_folder,
            is_ignored: true,
            ..Entry::file(path)
        }
    }
}

impl Node {
    /// Walks down by each name, made as needed, without recursion, as a path
    /// may be thousands of folders deep.
    fn insert(&mut self, entry: &Entry) {
        let mut node = self;
        let mut parts = entry.path.split('/').peekable();
        let mut end = 0;
        while let Some(name) = parts.next() {
            end += name.len();
            let is_leaf = parts.peek().is_none();
            let is_folder = !is_leaf || entry.is_folder;
            let key = (name.to_owned(), is_folder);
            let index = match node.by_name.get(&key) {
                Some(index) => *index,
                None => {
                    node.children.push(Node {
                        name: name.to_owned(),
                        path: entry.path[..end].to_owned(),
                        is_folder,
                        ..Node::default()
                    });
                    node.by_name.insert(key, node.children.len() - 1);
                    node.children.len() - 1
                }
            };
            node = &mut node.children[index];
            if is_leaf {
                node.is_repository |= entry.is_repository;
                node.is_ignored |= entry.is_ignored;
            }
            end += 1;
        }
    }
}

/// The rows as the panel draws them.
pub(super) fn file_tree_rows(inputs: &TreeInputs<'_>) -> Vec<FileTreeRow> {
    let marks = marked_changes(inputs);
    let entries = entries(inputs, &marks);
    if !inputs.filter.is_empty() {
        return filtered_rows(inputs, &entries, &marks);
    }
    let mut root = Node::default();
    for entry in &entries {
        root.insert(entry);
    }
    let holding = inputs.changes.folders_holding_changes();
    let off_disk = OffDiskPaths::of(inputs);
    let mut rows = Vec::new();
    // Children last-first, so the first sorted comes off the stack first.
    let mut stack: Vec<(&Node, usize)> = sorted(&root.children)
        .into_iter()
        .rev()
        .map(|node| (node, 0))
        .collect();
    while let Some((node, depth)) = stack.pop() {
        let (node, name) = match inputs.page {
            FilesPage::Changes => merged_chain(node),
            FilesPage::Files => (node, node.name.clone()),
        };
        let is_expanded = node.is_folder
            && (!node.is_repository || inputs.page == FilesPage::Files)
            && inputs.is_expanded(&node.path);
        rows.push(row(
            node,
            name,
            depth,
            is_expanded,
            &holding,
            &marks,
            &off_disk,
        ));
        if is_expanded {
            stack.extend(
                sorted(&node.children)
                    .into_iter()
                    .rev()
                    .map(|child| (child, depth + 1)),
            );
        }
    }
    rows
}

/// Folders first, then Finder's order.
fn sorted(nodes: &[Node]) -> Vec<&Node> {
    let mut sorted: Vec<&Node> = nodes.iter().collect();
    sorted.sort_by(|a, b| {
        b.is_folder
            .cmp(&a.is_folder)
            .then_with(|| finder_order(&a.name, &b.name))
    });
    sorted
}

/// A folder whose only child is a folder, not a repository, is one row
/// named for them both.
fn merged_chain(node: &Node) -> (&Node, String) {
    let mut node = node;
    let mut name = node.name.clone();
    while node.is_folder && !node.is_repository {
        let [only] = node.children.as_slice() else {
            break;
        };
        if !only.is_folder || only.is_repository {
            break;
        }
        name = format!("{name}/{}", only.name);
        node = only;
    }
    (node, name)
}

fn row(
    node: &Node,
    name: String,
    depth: usize,
    is_expanded: bool,
    holding: &BTreeSet<String>,
    marks: &FileTreeChanges,
    off_disk: &OffDiskPaths<'_>,
) -> FileTreeRow {
    let change = (!node.is_folder || node.is_repository)
        .then(|| marks.get(&node.path))
        .flatten();
    FileTreeRow {
        path: node.path.clone(),
        name,
        parent_folder: None,
        depth,
        is_folder: node.is_folder,
        is_expanded,
        is_repository: node.is_repository,
        change: change.map(|it| it.kind),
        lines: change.and_then(|it| counted(it.lines)),
        shows_change_dot: node.is_folder
            && !node.is_repository
            && !is_expanded
            && holding.contains(&node.path),
        is_ignored: node.is_ignored,
        is_openable: is_openable(&node.path, off_disk),
    }
}

/// The files a sparse checkout leaves off disk, the worktree's and each opened
/// repository's under its folder.
struct OffDiskPaths<'a> {
    by_folder: Vec<(&'a str, HashSet<&'a str>)>,
}

impl<'a> OffDiskPaths<'a> {
    fn of(inputs: &TreeInputs<'a>) -> OffDiskPaths<'a> {
        let mut by_folder = vec![("", inputs.listing)];
        let opened = read_and_open_repositories(inputs);
        by_folder.extend(opened.into_iter().map(|(it, read)| (it.as_str(), read)));
        let off_disk = |listing: &'a FileListing| listing.not_checked_out.iter();
        OffDiskPaths {
            by_folder: by_folder
                .into_iter()
                .map(|(folder, listing)| (folder, off_disk(listing).map(String::as_str).collect()))
                .filter(|(_, paths): &(_, HashSet<&str>)| !paths.is_empty())
                .collect(),
        }
    }

    fn contains(&self, path: &str) -> bool {
        self.by_folder.iter().any(|(folder, paths)| {
            let inside = match folder.is_empty() {
                true => Some(path),
                false => path
                    .strip_prefix(folder)
                    .and_then(|rest| rest.strip_prefix('/')),
            };
            inside.is_some_and(|path| paths.contains(path))
        })
    }
}

fn is_openable(path: &str, off_disk: &OffDiskPaths<'_>) -> bool {
    can_name_a_file(path) && !off_disk.contains(path)
}

fn counted(lines: FileLines) -> Option<(usize, usize)> {
    match lines {
        FileLines::Counted {
            insertions,
            deletions,
        } => Some((insertions, deletions)),
        FileLines::NotCounted | FileLines::Unscored => None,
    }
}

/// The changes the rows mark: the worktree's, and on Files each opened
/// repository's under its folder, which count in no Changes list.
fn marked_changes(inputs: &TreeInputs<'_>) -> FileTreeChanges {
    let mut marks = inputs.changes.clone();
    if inputs.page == FilesPage::Files {
        for (folder, read) in read_and_open_repositories(inputs) {
            for change in &read.changes {
                marks.add(&format!("{folder}/{}", change.path), change);
            }
        }
    }
    marks
}

/// The repositories read as they opened that are open now, as is each one around them.
fn read_and_open_repositories<'a>(inputs: &TreeInputs<'a>) -> Vec<(&'a String, &'a FileListing)> {
    inputs
        .read_repositories
        .iter()
        .filter(|(folder, _)| {
            folder_and_those_above(folder)
                .filter(|it| inputs.read_repositories.contains_key(*it))
                .all(|it| inputs.is_expanded(it))
        })
        .collect()
}

/// Every path the page lists, with what it is.
fn entries(inputs: &TreeInputs<'_>, marks: &FileTreeChanges) -> Vec<Entry> {
    let listing = inputs.listing;
    let mut submodules: HashSet<String> = listing.submodules.iter().cloned().collect();
    if inputs.page == FilesPage::Files {
        for (folder, read) in read_and_open_repositories(inputs) {
            submodules.extend(read.submodules.iter().map(|it| format!("{folder}/{it}")));
        }
    }
    let changes = match inputs.page {
        FilesPage::Files => marks,
        FilesPage::Changes => inputs.changes,
    };
    let mut entries: Vec<Entry> = changes
        .paths()
        .map(|path| {
            if changes.is_repository(path) || submodules.contains(path) {
                Entry::repository(path)
            } else {
                Entry::file(path)
            }
        })
        .collect();
    if inputs.page == FilesPage::Changes {
        return entries;
    }
    let mut add_listed = |prefix: &str, tracked: &[String], untracked: &[String]| {
        for path in tracked {
            let path = format!("{prefix}{path}");
            entries.push(match submodules.contains(&path) {
                true => Entry::repository(&path),
                false => Entry::file(&path),
            });
        }
        for path in untracked {
            let path = format!("{prefix}{path}");
            entries.push(match path.strip_suffix('/') {
                Some(folder) => Entry::repository(folder),
                None => Entry::file(&path),
            });
        }
    };
    add_listed("", &listing.tracked, &listing.untracked);
    for (folder, read) in read_and_open_repositories(inputs) {
        add_listed(&format!("{folder}/"), &read.tracked, &read.untracked);
    }
    for path in &listing.ignored {
        entries.push(match path.strip_suffix('/') {
            Some(folder) => Entry::ignored(folder, true),
            None => Entry::ignored(path, false),
        });
    }
    for (folder, read) in inputs.read_folders {
        if inputs
            .ignored_roots
            .is_open_from_its_root(folder, inputs.expanded)
        {
            entries.extend(
                read.entries
                    .iter()
                    .map(|it| Entry::ignored(&format!("{folder}/{}", it.name), it.is_folder)),
            );
        }
    }
    entries
}

/// The folder's own path, then each above it, the nearest first.
pub(super) fn folder_and_those_above(folder: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(folder), |it| it.rfind('/').map(|slash| &it[..slash]))
}

/// Every matching file flat, in path order, beside its folder; a repository
/// matches as a folder.
fn filtered_rows(
    inputs: &TreeInputs<'_>,
    entries: &[Entry],
    marks: &FileTreeChanges,
) -> Vec<FileTreeRow> {
    let mut matching: Vec<&Entry> = entries
        .iter()
        .filter(|it| !it.is_folder || it.is_repository)
        .filter(|it| folded_contains(&it.path, inputs.filter))
        .collect();
    matching.sort_by(|a, b| a.path.cmp(&b.path).then(a.is_folder.cmp(&b.is_folder)));
    matching.dedup_by(|a, b| a.path == b.path && a.is_folder == b.is_folder);
    let mut rows = Vec::new();
    let off_disk = OffDiskPaths::of(inputs);
    for entry in matching {
        let (parent_folder, name) = match entry.path.rfind('/') {
            Some(slash) => (
                Some(entry.path[..slash].to_owned()),
                entry.path[slash + 1..].to_owned(),
            ),
            None => (None, entry.path.clone()),
        };
        let change = marks.get(&entry.path);
        rows.push(FileTreeRow {
            path: entry.path.clone(),
            name,
            parent_folder,
            depth: 0,
            is_folder: entry.is_folder,
            is_expanded: entry.is_repository
                && inputs.page == FilesPage::Files
                && inputs.is_expanded(&entry.path),
            is_repository: entry.is_repository,
            change: change.map(|it| it.kind),
            lines: change.and_then(|it| counted(it.lines)),
            shows_change_dot: false,
            is_ignored: entry.is_ignored,
            is_openable: is_openable(&entry.path, &off_disk),
        });
    }
    rows
}
