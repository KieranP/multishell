//! What a worktree's files are listed with, page by page, and the order the
//! Changes page shows them in, which the All changes tab follows.

use std::collections::{HashMap, HashSet};

use gpui::App;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::{ChangeKind, ChangesSince, FileListing, FileListingOrder, StatusCounting};

use super::file_tree::{FileTreeChanges, FilesPage, IgnoredRoots, TreeInputs, file_tree_rows};
use super::pane_toggle::PanelPage;
use super::worktree_panel::ListingKey;
use crate::git_state;
use crate::workspace_state::saved_workspace;

/// A changed file as the Changes list shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListedChange {
    pub(crate) path: String,
    pub(crate) kind: ChangeKind,
    pub(crate) lines: Option<(usize, usize)>,
}

/// The changed files in the Changes list's order with every folder open; a
/// submodule or nested repository listed as a change is left out, as the list leaves it.
pub(crate) fn changes_in_list_order(listing: &FileListing) -> Vec<ListedChange> {
    let changes = FileTreeChanges::new(&listing.changes);
    let none = HashSet::new();
    let rows = file_tree_rows(&TreeInputs {
        listing,
        ignored_roots: &IgnoredRoots::default(),
        changes: &changes,
        page: FilesPage::Changes,
        expanded: &none,
        collapsed: &none,
        filter: "",
        read_folders: &HashMap::new(),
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
    saved_workspace(cx)?.worktree(worktree)?;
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
        counting: StatusCounting {
            indicator: workspace.git_status_indicator,
            algorithm: workspace.diff_algorithm,
        },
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
    if page != PanelPage::Changes || workspace.change_scope == ChangeScope::Modified {
        return Some(ChangesSince::Head);
    }
    let base = git_state::default_branch_of(project, cx)?;
    Some(ChangesSince::BranchedFrom(base.full_name.clone()))
}
