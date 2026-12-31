//! The tree kept for a page that lists files, built again only once the paths it lists have
//! moved, and the rows worked out from it. See docs/design/files/panel.md.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Context, Task};

use super::FilesPanel;
use super::file_tree::{
    FileTree, FileTreeChanges, FileTreeRow, FilesPage, ListedPaths, TreeInputs,
    have_same_changed_paths, have_same_paths,
};
use super::listing_order::counted_since;
use super::panel_page::PanelPage;
use super::worktree_panel::{BuiltRows, LandedListing, WorktreePanel};

/// In a release build a tree this large takes a draw longer than a frame. A smaller one built
/// off the main thread would only flash an empty panel.
const BUILT_IN_PLACE_BELOW: usize = 20_000;

#[derive(Default)]
pub(super) struct KeptTree {
    tree: Option<Arc<FileTree>>,
    /// How often the paths have moved, and how often they had as the kept one was begun.
    moves: usize,
    built_after: Option<usize>,
    building: Option<Task<()>>,
}

impl KeptTree {
    #[cfg(test)]
    pub(super) fn tree_for_test(&self) -> Option<Arc<FileTree>> {
        self.tree.clone()
    }

    fn is_current(&self) -> bool {
        self.built_after == Some(self.moves)
    }

    /// `false` for one begun before the tree kept now was.
    fn keep(&mut self, tree: Arc<FileTree>, begun_after: usize) -> bool {
        let is_newer = self.built_after.is_none_or(|kept| kept < begun_after);
        if is_newer {
            self.tree = Some(tree);
            self.built_after = Some(begun_after);
        }
        is_newer
    }
}

fn files_page(page: PanelPage) -> FilesPage {
    match page {
        PanelPage::Changes => FilesPage::Changes,
        _ => FilesPage::Files,
    }
}

impl WorktreePanel {
    /// The trees stay where it lists the same paths.
    pub(super) fn show_listing(&mut self, landed: LandedListing) {
        let last = self.listing.as_ref();
        if !last.is_some_and(|last| have_same_paths(&last.files, &landed.files)) {
            self.files_tree.moves += 1;
        }
        let counts_as_before = last.is_some_and(|last| last.since == landed.since);
        if !counts_as_before {
            self.changes_tree = KeptTree::default();
        } else if !last.is_some_and(|last| have_same_changed_paths(&last.files, &landed.files)) {
            self.changes_tree.moves += 1;
        }
        self.listing = Some(landed);
        self.built_rows = None;
    }

    /// What was read in an open folder holds other paths than before.
    pub(super) fn opened_folder_moved(&mut self) {
        self.files_tree.moves += 1;
        self.built_rows = None;
    }

    fn kept_tree(&mut self, page: FilesPage) -> &mut KeptTree {
        match page {
            FilesPage::Files => &mut self.files_tree,
            FilesPage::Changes => &mut self.changes_tree,
        }
    }

    /// `None` where nothing is listed yet, or the kept tree is of the paths listed now.
    fn paths_to_build(&mut self, page: FilesPage) -> Option<ListedPaths> {
        if self.kept_tree(page).is_current() {
            return None;
        }
        Some(ListedPaths {
            page,
            listing: self.listing.as_ref()?.files.clone(),
            read_ignored_folders: self.ignored_folders.contents.clone(),
            read_repositories: self.repositories.contents.clone(),
        })
    }

    fn build_now(&mut self, paths: &ListedPaths) {
        let kept = self.kept_tree(paths.page);
        let moves = kept.moves;
        kept.keep(Arc::new(FileTree::of(paths)), moves);
        self.built_rows = None;
    }
}

impl FilesPanel {
    /// The page's rows as the paths listed now have them, for whoever acts on one.
    pub(crate) fn rows(&mut self, page: PanelPage, cx: &App) -> Rc<Vec<FileTreeRow>> {
        if let Some((_, state)) = self.shown_state_mut()
            && let Some(paths) = state.paths_to_build(files_page(page))
        {
            state.build_now(&paths);
        }
        self.rows_of_kept_tree(page, cx)
    }

    /// The rows to draw. While a large tree is built off the main thread they are the last one's.
    pub(super) fn drawn_rows(
        &mut self,
        page: PanelPage,
        cx: &mut Context<FilesPanel>,
    ) -> Rc<Vec<FileTreeRow>> {
        if let Some((_, state)) = self.shown_state_mut()
            && let Some(paths) = state.paths_to_build(files_page(page))
        {
            if paths.count() < BUILT_IN_PLACE_BELOW {
                state.build_now(&paths);
            } else {
                self.build_off_the_main_thread(paths, cx);
            }
        }
        self.rows_of_kept_tree(page, cx)
    }

    /// One at a time: a build cannot be stopped, and the draw its landing asks for begins the
    /// next where the paths moved meanwhile.
    fn build_off_the_main_thread(&mut self, paths: ListedPaths, cx: &mut Context<FilesPanel>) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        let page = paths.page;
        let kept = state.kept_tree(page);
        if kept.building.is_some() {
            return;
        }
        let begun_after = kept.moves;
        let build = cx
            .background_executor()
            .spawn(async move { Arc::new(FileTree::of(&paths)) });
        kept.building = Some(cx.spawn(async move |panel, cx| {
            let tree = build.await;
            let _gone = panel.update(cx, |panel, cx| {
                let Some(state) = panel.worktrees.get_mut(&worktree) else {
                    return;
                };
                let kept = state.kept_tree(page);
                kept.building = None;
                if kept.keep(tree, begun_after) {
                    state.built_rows = None;
                }
                cx.notify();
            });
        }));
    }

    /// Worked out again only after the tree, a count, an opened folder or the filter moved.
    fn rows_of_kept_tree(&mut self, page: PanelPage, cx: &App) -> Rc<Vec<FileTreeRow>> {
        let Some(worktree) = self.worktree.clone() else {
            return Rc::default();
        };
        let since = counted_since(&worktree, page, cx);
        let state = self.worktrees.entry(worktree).or_default();
        if let Some(built) = &state.built_rows
            && (built.page, &built.since) == (page, &since)
        {
            return built.rows.clone();
        }
        let is_counted_so = |it: &LandedListing| Some(&it.since) == since.as_ref();
        let landed = state.listing.as_ref();
        let landed = landed.filter(|it| page != PanelPage::Changes || is_counted_so(it));
        let kept = match files_page(page) {
            FilesPage::Files => &state.files_tree,
            FilesPage::Changes => &state.changes_tree,
        };
        let no_changes = FileTreeChanges::default();
        let rows = match (landed, &kept.tree) {
            (Some(landed), Some(tree)) => tree.rows(&TreeInputs {
                ignored_roots: &landed.ignored_roots,
                changes: match is_counted_so(landed) {
                    true => &landed.changes,
                    false => &no_changes,
                },
                expanded: &state.expanded,
                collapsed: &state.collapsed,
                filter: &state.filter,
                read_repositories: &state.repositories.contents,
            }),
            _ => Vec::new(),
        };
        let rows = Rc::new(rows);
        state.built_rows = Some(BuiltRows {
            page,
            since,
            rows: rows.clone(),
        });
        rows
    }
}
