//! The menu a right click on a row opens, on the Files, Changes and Search
//! pages alike.

use gpui::{AnyElement, Context, Pixels, Point};

use super::FilesPanel;
use crate::components::context_menu::{ContextMenuColors, MenuPlacement, context_menu, dismissing};
use crate::file_actions::file_menu_items;
use crate::metrics::Metrics;
use crate::theme::Theme;

/// The row whose menu is open, and where the click that opened it fell.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RowMenu {
    path: String,
    position: Point<Pixels>,
}

impl FilesPanel {
    pub(super) fn open_row_menu(
        &mut self,
        path: String,
        position: Point<Pixels>,
        cx: &mut Context<FilesPanel>,
    ) {
        self.row_menu = Some(RowMenu { path, position });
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
        let items = file_menu_items(worktree, &menu.path, menu_of, cx)?;
        let position = menu.position;
        Some(context_menu(
            MenuPlacement::At(position),
            items,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismissing(menu, menu_of, cx),
        ))
    }
}
