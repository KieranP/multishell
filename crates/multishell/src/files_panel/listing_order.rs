//! What a worktree's files are listed with, page by page, and the order the
//! Changes page shows them in, which the All changes tab follows.

use std::collections::{HashMap, HashSet};

use gpui::App;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::{ChangeKind, ChangesSince, FileListing, FileListingOrder};

use super::file_tree::{FileTree, FileTreeChanges, IgnoredRoots, TreeInputs};
use super::panel_page::PanelPage;
use super::worktree_panel::ListingKey;
use crate::git_state;
use crate::git_state::line_counts::LineCounts;
use crate::workspace_state::{listed_worktree, saved_workspace};

/// A changed file as the Changes list shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListedChange {
    pub(crate) path: String,
    pub(crate) kind: ChangeKind,
    pub(crate) lines: Option<LineCounts>,
}

/// The changed files in the Changes list's order with every folder open; a
/// submodule or nested repository listed as a change is left out, as the list leaves it.
pub(crate) fn changes_in_list_order(listing: &FileListing) -> Vec<ListedChange> {
    let changes = FileTreeChanges::new(&listing.changes);
    let none = HashSet::new();
    let rows = FileTree::of_changes(listing).rows(&TreeInputs {
        ignored_roots: &IgnoredRoots::default(),
        changes: &changes,
        expanded: &none,
        collapsed: &none,
        filter: "",
        read_repositories: &HashMap::new(),
    });
    rows.into_iter()
        .filter(|row| !row.is_folder && !row.is_repository)
        .filter_map(|row| {
            Some(ListedChange {
                kind: row.change?,
                lines: row.lines,
                path: row.path,
            })
        })
        .collect()
}

/// What the All changes tab lists a worktree's files with: as the Changes page
/// does, but from `HEAD` under Branch with no base.
pub(crate) fn changes_listing_order(worktree: &WorktreeId, cx: &App) -> Option<FileListingOrder> {
    listed_worktree(worktree, cx)?;
    let since = counted_since(worktree, PanelPage::Changes, cx);
    listing_order(since.unwrap_or(ChangesSince::Head), cx)
}

/// `None` where `page` has nothing to list, under Branch with no base.
pub(crate) fn listing_key(worktree: &WorktreeId, page: PanelPage, cx: &App) -> Option<ListingKey> {
    let since = counted_since(worktree, page, cx)?;
    let marks = git_state::file_marks_of(worktree, cx);
    let is_from_base = since != ChangesSince::Head;
    Some(ListingKey {
        order: listing_order(since, cx)?,
        listing_mark: marks.map(|it| it.listing),
        contents_mark: marks.filter(|_| is_from_base).map(|it| it.contents),
    })
}

fn listing_order(since: ChangesSince, cx: &App) -> Option<FileListingOrder> {
    let workspace = saved_workspace(cx)?;
    Some(FileListingOrder {
        since,
        counting: git_state::status_counting(workspace),
        lists_ignored: workspace.shows_ignored_files,
    })
}

/// What `page` counts the worktree's changes from; `None` under Branch while
/// its project has no base, found or looked for.
pub(super) fn counted_since(
    worktree: &WorktreeId,
    page: PanelPage,
    cx: &App,
) -> Option<ChangesSince> {
    let workspace = saved_workspace(cx)?;
    let project = &workspace.worktree(worktree)?.project_id;
    git_state::changes_since(scope_of(page, workspace.change_scope), project, cx)
}

/// Every page but Changes lists the uncommitted changes, whatever Changes' switch is on.
pub(super) fn scope_of(page: PanelPage, changes_scope: ChangeScope) -> ChangeScope {
    match page {
        PanelPage::Changes => changes_scope,
        _ => ChangeScope::Modified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changes_page_follows_the_scope_its_switch_is_on() {
        for chosen in [ChangeScope::Branch, ChangeScope::Modified] {
            assert_eq!(scope_of(PanelPage::Changes, chosen), chosen);
            assert_eq!(scope_of(PanelPage::Files, chosen), ChangeScope::Modified);
        }
    }
}
