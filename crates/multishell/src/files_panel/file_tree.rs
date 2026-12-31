//! The Files panel's rows: a worktree's files as a tree, or its changes, or a
//! filter's matches flat. See docs/design/files/panel.md.

mod changes;
mod ignored_roots;
mod listed_paths;
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use multishell_core::shared::text::folded;
use multishell_git::{ChangeKind, FileLines, FileListing};

use crate::files::can_name_a_file;
use crate::finder_order::finder_order;
use crate::git_state::line_counts::LineCounts;

pub(crate) use changes::FileTreeChanges;
pub(crate) use ignored_roots::IgnoredRoots;
use listed_paths::{Entry, changed_entries};
pub(super) use listed_paths::{ListedPaths, have_same_changed_paths, have_same_paths};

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
    pub(crate) lines: Option<LineCounts>,
    /// A shut folder holding a change shows a dot.
    pub(crate) shows_change_dot: bool,
    pub(crate) is_ignored: bool,
    /// Not for a name that is not UTF-8, nor a path a sparse checkout left off disk.
    pub(crate) is_openable: bool,
}

impl FileTreeRow {
    /// An unchanged file at the top of the worktree.
    #[cfg(test)]
    pub(crate) fn of_file_for_test(name: &str) -> FileTreeRow {
        FileTreeRow {
            path: name.to_owned(),
            name: name.to_owned(),
            parent_folder: None,
            depth: 0,
            is_folder: false,
            is_expanded: false,
            is_repository: false,
            change: None,
            lines: None,
            shows_change_dot: false,
            is_ignored: false,
            is_openable: true,
        }
    }

    /// Its file's comments to send. A folder takes none, though one that
    /// replaced a file shares its path.
    pub(super) fn pending_comments(&self, pending: &HashMap<String, usize>) -> usize {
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

/// What the panel has opened and filtered, and the changes its rows mark.
pub(super) struct TreeInputs<'a> {
    pub(super) ignored_roots: &'a IgnoredRoots,
    pub(super) changes: &'a FileTreeChanges,
    /// The Files page's open folders.
    pub(super) expanded: &'a HashSet<String>,
    /// The Changes page's shut folders.
    pub(super) collapsed: &'a HashSet<String>,
    pub(super) filter: &'a str,
    /// Each submodule or nested clone read as a repository of its own as it
    /// opened, by its folder; one nobody initialised lists empty.
    pub(super) read_repositories: &'a HashMap<String, Arc<FileListing>>,
}

struct Node {
    path: String,
    /// Where its name starts in `path`.
    name_start: usize,
    parent: usize,
    children: Vec<usize>,
    is_folder: bool,
    is_repository: bool,
    is_ignored: bool,
    /// Left out by a sparse checkout.
    is_off_disk: bool,
}

impl Node {
    fn name(&self) -> &str {
        self.path.get(self.name_start..).unwrap_or_default()
    }
}

/// The worktree's own node, above every other.
const TOP: usize = 0;

/// Every path a page lists, shut or not, so opening a folder or counting a line builds none
/// again. One list, as nodes owning nodes are dropped by a call per path part.
pub(super) struct FileTree {
    page: FilesPage,
    nodes: Vec<Node>,
}

impl FileTree {
    pub(super) fn of(paths: &ListedPaths) -> FileTree {
        FileTree::of_entries(paths.page, &paths.entries())
    }

    /// The Changes page's.
    pub(super) fn of_changes(listing: &FileListing) -> FileTree {
        FileTree::of_entries(FilesPage::Changes, &changed_entries(listing))
    }

    /// Without recursion, as a path may be thousands of folders deep.
    fn of_entries(page: FilesPage, entries: &[Entry]) -> FileTree {
        let mut nodes = vec![Node {
            path: String::new(),
            name_start: 0,
            parent: TOP,
            children: Vec::new(),
            is_folder: true,
            is_repository: false,
            is_ignored: false,
            is_off_disk: false,
        }];
        let mut by_name: HashMap<(usize, bool, &str), usize> = HashMap::new();
        for entry in entries {
            let mut parent = TOP;
            let mut name_start = 0;
            let mut parts = entry.path.split('/').peekable();
            while let Some(name) = parts.next() {
                let is_leaf = parts.peek().is_none();
                let is_folder = !is_leaf || entry.is_folder;
                let name_end = name_start + name.len();
                let index = *by_name.entry((parent, is_folder, name)).or_insert_with(|| {
                    nodes.push(Node {
                        path: entry.path.get(..name_end).unwrap_or_default().to_owned(),
                        name_start,
                        parent,
                        children: Vec::new(),
                        is_folder,
                        is_repository: false,
                        is_ignored: false,
                        is_off_disk: false,
                    });
                    let index = nodes.len() - 1;
                    if let Some(parent) = nodes.get_mut(parent) {
                        parent.children.push(index);
                    }
                    index
                });
                if is_leaf && let Some(node) = nodes.get_mut(index) {
                    node.is_repository |= entry.is_repository;
                    node.is_ignored |= entry.is_ignored;
                    node.is_off_disk |= entry.is_off_disk;
                }
                parent = index;
                name_start = name_end + 1;
            }
        }
        for index in 0..nodes.len() {
            let children = nodes.get_mut(index).map(|it| &mut it.children);
            let mut children = children.map(std::mem::take).unwrap_or_default();
            children.sort_by(|a, b| match (nodes.get(*a), nodes.get(*b)) {
                (Some(a), Some(b)) => in_list_order(a, b),
                _ => Ordering::Equal,
            });
            if let Some(node) = nodes.get_mut(index) {
                node.children = children;
            }
        }
        FileTree { page, nodes }
    }

    /// The rows as the panel draws them.
    pub(super) fn rows(&self, inputs: &TreeInputs<'_>) -> Vec<FileTreeRow> {
        let marks = self.marked_changes(inputs);
        if !inputs.filter.is_empty() {
            return self.filtered_rows(inputs, &marks);
        }
        let holding = inputs.changes.folders_holding_changes();
        let mut rows = Vec::new();
        // Children last-first, so the first comes off the stack first.
        let below = |node: &Node, depth: usize| -> Vec<(usize, usize)> {
            let last_first = node.children.iter().rev();
            last_first.map(|child| (*child, depth)).collect()
        };
        let top = self.nodes.get(TOP);
        let mut stack = top.map_or_else(Vec::new, |top| below(top, 0));
        while let Some((index, depth)) = stack.pop() {
            let Some(node) = self.nodes.get(index) else {
                continue;
            };
            let (node, name) = match self.page {
                FilesPage::Changes => self.merged_chain(node),
                FilesPage::Files => (node, node.name().to_owned()),
            };
            let is_expanded = node.is_folder
                && (!node.is_repository || self.page == FilesPage::Files)
                && self.is_expanded(&node.path, inputs);
            rows.push(row(node, name, depth, is_expanded, holding, &marks));
            if is_expanded {
                stack.extend(below(node, depth + 1));
            }
        }
        rows
    }

    fn is_expanded(&self, folder: &str, inputs: &TreeInputs<'_>) -> bool {
        match self.page {
            FilesPage::Files => inputs.expanded.contains(folder),
            FilesPage::Changes => !inputs.collapsed.contains(folder),
        }
    }

    /// The changes the rows mark: the worktree's, and on Files each read
    /// repository's under its folder, which count in no Changes list.
    fn marked_changes<'a>(&self, inputs: &TreeInputs<'a>) -> Cow<'a, FileTreeChanges> {
        let mut marks = Cow::Borrowed(inputs.changes);
        if self.page == FilesPage::Files {
            for (folder, read) in inputs.read_repositories {
                for change in &read.changes {
                    let path = format!("{folder}/{}", change.path);
                    marks.to_mut().add(&path, change);
                }
            }
        }
        marks
    }

    /// A folder whose only child is a folder, not a repository, is one row
    /// named for them both.
    fn merged_chain<'a>(&'a self, node: &'a Node) -> (&'a Node, String) {
        let mut node = node;
        let mut name = node.name().to_owned();
        while node.is_folder && !node.is_repository {
            let [only] = node.children.as_slice() else {
                break;
            };
            let only = self.nodes.get(*only);
            let Some(only) = only.filter(|it| it.is_folder && !it.is_repository) else {
                break;
            };
            name = format!("{name}/{}", only.name());
            node = only;
        }
        (node, name)
    }

    /// Every matching file flat, in path order, beside its folder; a repository
    /// matches as a folder.
    fn filtered_rows(&self, inputs: &TreeInputs<'_>, marks: &FileTreeChanges) -> Vec<FileTreeRow> {
        let filter = folded(inputs.filter);
        let mut matching: Vec<&Node> = self
            .nodes
            .iter()
            .skip(TOP + 1)
            .filter(|it| !it.is_folder || it.is_repository)
            .filter(|it| folded(&it.path).contains(&filter))
            .filter(|it| !self.is_shut_out(it, inputs))
            .collect();
        matching.sort_by(|a, b| {
            let by_path = a.path.cmp(&b.path);
            by_path.then(a.is_folder.cmp(&b.is_folder))
        });
        let holding = inputs.changes.folders_holding_changes();
        let rows = matching.into_iter().map(|node| {
            let folder = node.name_start.checked_sub(1);
            let folder = folder.and_then(|slash| node.path.get(..slash));
            let is_expanded = node.is_repository
                && self.page == FilesPage::Files
                && self.is_expanded(&node.path, inputs);
            let name = node.name().to_owned();
            FileTreeRow {
                parent_folder: folder.map(str::to_owned),
                ..row(node, name, 0, is_expanded, holding, marks)
            }
        });
        rows.collect()
    }

    /// Whether a filter leaves `node` out, read from a repository or an ignored folder that is
    /// shut, or that one around it shuts.
    fn is_shut_out(&self, node: &Node, inputs: &TreeInputs<'_>) -> bool {
        if self.page == FilesPage::Changes {
            return false;
        }
        let mut above = std::iter::successors(self.nodes.get(node.parent), |it| {
            self.nodes.get(it.parent).filter(|_| !it.path.is_empty())
        });
        let is_in_shut_repository =
            above.any(|it| it.is_repository && !inputs.expanded.contains(&it.path));
        let roots = inputs.ignored_roots;
        is_in_shut_repository
            || (node.is_ignored && roots.is_in_shut_folder(&node.path, inputs.expanded))
    }
}

/// Folders first, then Finder's order.
fn in_list_order(a: &Node, b: &Node) -> Ordering {
    let folders_first = b.is_folder.cmp(&a.is_folder);
    folders_first.then_with(|| finder_order(a.name(), b.name()))
}

fn row(
    node: &Node,
    name: String,
    depth: usize,
    is_expanded: bool,
    holding: &BTreeSet<String>,
    marks: &FileTreeChanges,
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
        is_openable: is_openable(node),
    }
}

fn is_openable(node: &Node) -> bool {
    can_name_a_file(&node.path) && !node.is_off_disk
}

fn counted(lines: FileLines) -> Option<LineCounts> {
    match lines {
        FileLines::Counted {
            insertions,
            deletions,
        } => Some(LineCounts::new(insertions, deletions)),
        FileLines::NotCounted | FileLines::Unscored => None,
    }
}

/// The folder's own path, then each above it, the nearest first.
pub(super) fn folder_and_those_above(folder: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(folder), |it| Some(it.rsplit_once('/')?.0))
}
