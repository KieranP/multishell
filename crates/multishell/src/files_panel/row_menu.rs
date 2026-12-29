//! The menu a right click on a row opens: a file's on the Files, Changes and
//! Search pages alike, and a comment's on Review.

use gpui::{AnyElement, Context, Pixels, Point};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_ui::components::context_menu::{ContextMenuItem, menu_at_click};
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::Theme;

use super::FilesPanel;
use crate::file_actions::file_menu_items;
use crate::review_comments::chip::remove_title;
use crate::review_comments::{comment_in, remove_comment};

/// The row whose menu is open, and where the click that opened it fell.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RowMenu {
    target: RowMenuTarget,
    position: Point<Pixels>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum RowMenuTarget {
    File(String),
    Comment(ReviewCommentId),
}

impl FilesPanel {
    pub(super) fn open_row_menu(
        &mut self,
        target: RowMenuTarget,
        position: Point<Pixels>,
        cx: &mut Context<FilesPanel>,
    ) {
        self.row_menu = Some(RowMenu { target, position });
        cx.notify();
    }

    pub(super) fn row_menu_view(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<FilesPanel>,
    ) -> Option<AnyElement> {
        let menu = self.row_menu.clone()?;
        let worktree = self.worktree.as_ref()?;
        let menu_of: fn(&mut FilesPanel) -> &mut Option<RowMenu> = |panel| &mut panel.row_menu;
        let items = match &menu.target {
            RowMenuTarget::File(path) => file_menu_items(worktree, path, menu_of, cx)?,
            RowMenuTarget::Comment(id) => vec![self.remove_comment_item(*id, cx)?],
        };
        Some(menu_at_click(
            menu.position,
            items,
            menu,
            menu_of,
            theme,
            metrics,
            cx,
        ))
    }

    /// `None` for a comment gone since its menu opened.
    fn remove_comment_item(
        &self,
        id: ReviewCommentId,
        cx: &Context<FilesPanel>,
    ) -> Option<ContextMenuItem> {
        let worktree = self.worktree.clone()?;
        let comment = comment_in(&worktree, id, cx)?;
        let remove = cx.listener(move |panel, _, _, cx| {
            panel.row_menu = None;
            remove_comment(&worktree, id, cx);
            cx.notify();
        });
        Some(ContextMenuItem::new(remove_title(comment), remove))
    }
}
