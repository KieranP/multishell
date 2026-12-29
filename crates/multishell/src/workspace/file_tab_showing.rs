//! A worktree's file and All changes tabs, opened or turned to with the keyboard in them.

use gpui::{Context, Entity, Window};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::worktree::WorktreeId;

use super::{Workspace, worktree_in_view};
use crate::files::{AllChangesTab, FileTab, GoTo, HostsReviewCards};
use crate::review_comments::{comment_in, select_comment};
use crate::tabs::TabArea;
use crate::workspace_state::{change, saved_workspace};

impl Workspace {
    /// The All changes tab, opened if closed, with the keyboard in it.
    pub(super) fn show_all_changes(
        &mut self,
        worktree: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<AllChangesTab>> {
        let tab = change(cx, |store| store.open_all_changes_tab(worktree)).flatten()?;
        self.turn_to_view(worktree, |area| area.all_changes_tab(tab.id), window, cx)
    }

    /// A Changes row shows the All changes tab at its file, expanding the
    /// file if collapsed.
    pub(super) fn show_all_changes_at(
        &mut self,
        worktree: &WorktreeId,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if let Some(view) = self.show_all_changes(worktree, window, cx) {
            view.update(cx, |view, cx| view.reveal(path, cx));
        }
    }

    /// The comment's card, outlined: in the All changes tab where its group
    /// shows it and it has the file's rows, else in the file's own tab.
    pub(super) fn show_review_comment(
        &mut self,
        worktree: &WorktreeId,
        comment: ReviewCommentId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(path) = comment_in(worktree, comment, cx).map(|it| it.path.clone()) else {
            return;
        };
        select_comment(worktree, comment, cx);
        let in_all_changes = self
            .shown_all_changes_tab(worktree, cx)
            .filter(|view| view.read(cx).shows_rows_of(&path));
        if let Some(view) = in_all_changes {
            self.show_all_changes(worktree, window, cx);
            view.update(cx, |view, cx| view.reveal_comment(comment, cx));
        } else if let Some(view) = self.show_file_view(worktree, &path, window, cx) {
            view.update(cx, |view, cx| view.go_to_comment(comment, cx));
        }
    }

    /// The worktree's All changes tab, where it is the tab its group shows.
    fn shown_all_changes_tab(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<AllChangesTab>> {
        let saved = saved_workspace(cx)?;
        let mut tabs = saved.all_changes_tabs.iter();
        let tab = tabs.find(|tab| tab.worktree_id == *worktree)?;
        let is_shown = saved.is_shown_in_group(tab.id, tab.group_id);
        let id = is_shown.then_some(tab.id)?;
        let area = self.tab_area_of(worktree, cx)?;
        area.read(cx).all_changes_tab(id).cloned()
    }

    pub(super) fn show_file_tab(
        &mut self,
        worktree: &WorktreeId,
        path: &str,
        go_to: Option<GoTo>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let Some(view) = self.show_file_view(worktree, path, window, cx) else {
            return false;
        };
        if let Some(go_to) = go_to {
            view.update(cx, |view, cx| view.go_to(go_to, window, cx));
        }
        true
    }

    /// The file's tab, opened or turned to, with the keyboard in it.
    fn show_file_view(
        &mut self,
        worktree: &WorktreeId,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<FileTab>> {
        let tab = change(cx, |store| store.open_file_tab(path, worktree)).flatten()?;
        self.turn_to_view(worktree, |area| area.file_tab(tab.id), window, cx)
    }

    /// The view `picked` finds for a tab opened just now, with the keyboard in it.
    fn turn_to_view<V>(
        &mut self,
        worktree: &WorktreeId,
        picked: impl FnOnce(&TabArea) -> Option<&Entity<V>>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<V>> {
        let area = self.tab_area_of(worktree, cx)?;
        let view = area.update(cx, |area, cx| {
            area.settle_file_views(cx);
            picked(area).cloned()
        });
        self.hand_keyboard_to_tabs_in_view(worktree, window, cx);
        view
    }

    /// Left where it is for a worktree out of view, as the user may have turned
    /// away while its host was asked.
    fn hand_keyboard_to_tabs_in_view(
        &mut self,
        worktree: &WorktreeId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if worktree_in_view(cx) == Some(worktree) {
            self.return_keyboard(window, cx);
        }
    }
}
