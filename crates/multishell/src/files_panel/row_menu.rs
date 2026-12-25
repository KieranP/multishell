//! The menu a right click on a row opens: a file's on the Files, Changes and
//! Search pages alike, and a comment's on Review.

use gpui::{AnyElement, Context, Pixels, Point};
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, context_menu, dismissing,
};
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::Theme;

use super::FilesPanel;
use crate::file_actions::file_menu_items;
use crate::review_comments::chip::remove_title;
use crate::review_comments::{comments_in, remove_comment};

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
        let position = menu.position;
        Some(context_menu(
            MenuPlacement::At(position),
            items,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismissing(menu, menu_of, cx),
        ))
    }

    /// `None` for a comment gone since its menu opened.
    fn remove_comment_item(
        &self,
        id: ReviewCommentId,
        cx: &Context<FilesPanel>,
    ) -> Option<ContextMenuItem> {
        let worktree = self.worktree.clone()?;
        let mut comments = comments_in(&worktree, cx).iter();
        let comment = comments.find(|comment| comment.id == id)?;
        let remove = cx.listener(move |panel, _, _, cx| {
            panel.row_menu = None;
            remove_comment(&worktree, id, cx);
            cx.notify();
        });
        Some(ContextMenuItem::new(remove_title(comment), remove))
    }
}
