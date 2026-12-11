//! The Files panel's rows: a worktree's files as a tree, or its changes, or a
//! filter's matches flat. See Docs/design/files/panel.md.

mod changes;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};

use multishell_core::shared::finder_order::finder_order;
use multishell_core::shared::text::folded_contains;
use multishell_daemon::{ChangeKind, FileLines, FileListing, FolderEntry};

pub(crate) use changes::FileTreeChanges;

/// Which list the rows are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FilesPage {
    /// Every file, folders shut until opened.
    Files,
    /// The changes alone, folders open until shut, chains of one folder merged.
    Changes,
}

/// How strongly a row's name is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowEmphasis {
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
    /// A submodule or a repository nested in the worktree, which never opens.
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
    pub(crate) fn emphasis(&self) -> RowEmphasis {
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
pub(crate) struct TreeInputs<'a> {
    pub(crate) listing: &'a FileListing,
    pub(crate) changes: &'a FileTreeChanges,
    pub(crate) page: FilesPage,
    /// The Files page's open folders.
    pub(crate) expanded: &'a HashSet<String>,
    /// The Changes page's shut folders.
    pub(crate) collapsed: &'a HashSet<String>,
    pub(crate) filter: &'a str,
    /// Each ignored folder read from disk as it opened.
    pub(crate) read_folders: &'a HashMap<String, Vec<FolderEntry>>,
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
pub(crate) fn file_tree_rows(inputs: &TreeInputs<'_>) -> Vec<FileTreeRow> {
    let entries = entries(inputs);
    if !inputs.filter.is_empty() {
        return filtered_rows(inputs, &entries);
    }
    let mut root = Node::default();
    for entry in &entries {
        root.insert(entry);
    }
    let holding = inputs.changes.folders_holding_changes();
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
        let is_expanded = node.is_folder && !node.is_repository && inputs.is_expanded(&node.path);
        rows.push(row(node, name, depth, is_expanded, &holding, inputs));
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
    inputs: &TreeInputs<'_>,
) -> FileTreeRow {
    let change = (!node.is_folder || node.is_repository)
        .then(|| inputs.changes.get(&node.path))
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
        is_openable: !node.path.contains(char::REPLACEMENT_CHARACTER),
    }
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

/// Every path the page lists, with what it is.
fn entries(inputs: &TreeInputs<'_>) -> Vec<Entry> {
    let listing = inputs.listing;
    let changes = inputs.changes;
    let is_submodule = |path: &str| listing.submodules.iter().any(|it| it == path);
    let mut entries: Vec<Entry> = changes
        .paths()
        .map(|path| {
            if changes.is_repository(path) || is_submodule(path) {
                Entry::repository(path)
            } else {
                Entry::file(path)
            }
        })
        .collect();
    if inputs.page == FilesPage::Changes {
        return entries;
    }
    for path in &listing.tracked {
        entries.push(match is_submodule(path) {
            true => Entry::repository(path),
            false => Entry::file(path),
        });
    }
    for path in &listing.untracked {
        entries.push(match path.strip_suffix('/') {
            Some(folder) => Entry::repository(folder),
            None => Entry::file(path),
        });
    }
    for path in &listing.ignored {
        entries.push(match path.strip_suffix('/') {
            Some(folder) => Entry::ignored(folder, true),
            None => Entry::ignored(path, false),
        });
    }
    for (folder, read) in inputs.read_folders {
        if is_open_all_the_way(folder, inputs) {
            entries.extend(
                read.iter()
                    .map(|it| Entry::ignored(&format!("{folder}/{}", it.name), it.is_folder)),
            );
        }
    }
    entries
}

/// Whether the folder and every folder above it are open.
fn is_open_all_the_way(folder: &str, inputs: &TreeInputs<'_>) -> bool {
    let mut end = folder.len();
    loop {
        if !inputs.is_expanded(&folder[..end]) {
            return false;
        }
        match folder[..end].rfind('/') {
            Some(slash) => end = slash,
            None => return true,
        }
    }
}

/// Every matching file flat, in path order, beside its folder; a repository
/// matches as a folder.
fn filtered_rows(inputs: &TreeInputs<'_>, entries: &[Entry]) -> Vec<FileTreeRow> {
    let mut matching: Vec<&Entry> = entries
        .iter()
        .filter(|it| !it.is_folder || it.is_repository)
        .filter(|it| folded_contains(&it.path, inputs.filter))
        .collect();
    matching.sort_by(|a, b| a.path.cmp(&b.path).then(a.is_folder.cmp(&b.is_folder)));
    matching.dedup_by(|a, b| a.path == b.path && a.is_folder == b.is_folder);
    let mut rows = Vec::new();
    for entry in matching {
        let (parent_folder, name) = match entry.path.rfind('/') {
            Some(slash) => (
                Some(entry.path[..slash].to_owned()),
                entry.path[slash + 1..].to_owned(),
            ),
            None => (None, entry.path.clone()),
        };
        let change = inputs.changes.get(&entry.path);
        rows.push(FileTreeRow {
            path: entry.path.clone(),
            name,
            parent_folder,
            depth: 0,
            is_folder: entry.is_folder,
            is_expanded: false,
            is_repository: entry.is_repository,
            change: change.map(|it| it.kind),
            lines: change.and_then(|it| counted(it.lines)),
            shows_change_dot: false,
            is_ignored: entry.is_ignored,
            is_openable: !entry.path.contains(char::REPLACEMENT_CHARACTER),
        });
    }
    rows
}
