//! Starting a comment from a file tab's gutter: the + on the row under the
//! pointer, a press on it, and a drag from it over the lines to write on.

use gpui::{App, ClickEvent, Context, MouseMoveEvent, Pixels, Point, Window};

use super::diff_view::{VERTICAL_INSET, gutter_width, row_height};
use super::file_font;
use super::file_tab::{FileTab, Shown, shows_split};
use super::file_tab_selection::{column_rows, numbering};
use super::file_tab_view::measured_width;
use super::review::{GutterDrag, HostsReviewCards, line_selection, plus_width};
use super::row_gaps::Slot;
use super::text_selection::{SelectedColumn, column_at};
use crate::components::context_menu::ContextMenuItem;
use crate::words::t;

/// A row's gutter under the pointer, where its lines take a comment.
struct GutterSpot {
    column: SelectedColumn,
    row: usize,
    is_on_plus: bool,
}

impl FileTab {
    /// `None` over a card's gap or past the last row.
    fn row_at(&self, y: Pixels, cx: &App) -> Option<usize> {
        let (bounds, scrolled) = {
            let handle = &self.list.0.borrow().base_handle;
            (handle.bounds(), handle.offset())
        };
        let down = f32::from(y - bounds.origin.y - scrolled.y) - VERTICAL_INSET;
        if down < 0.0 {
            return None;
        }
        let slot = (down / row_height(file_font(cx).1)).floor() as usize;
        match self.cards.gaps.at(slot) {
            Slot::Row(row) => Some(row),
            Slot::Gap { .. } => None,
        }
    }

    fn gutter_spot(
        &self,
        position: Point<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Option<GutterSpot> {
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let is_split = shows_split(rows, cx);
        let count = if is_split { 2 } else { 1 };
        let bounds = self.list.0.borrow().base_handle.bounds();
        if !bounds.contains(&position) {
            return None;
        }
        let width = f32::from(bounds.size.width);
        let x = f32::from(position.x - bounds.origin.x);
        let column = SelectedColumn::at(column_at(x, width, count), is_split);
        let drawn = column_rows(rows, column)?;
        let (family, size) = file_font(cx);
        let height = row_height(size);
        let digit_width = measured_width(window, &family, size, "0");
        let in_column = x - column.index() as f32 * width / count as f32;
        if in_column >= gutter_width(drawn, numbering(column), digit_width, height) {
            return None;
        }
        let row = self
            .row_at(position.y, cx)
            .filter(|row| *row < drawn.len())?;
        line_selection(drawn, row, row, column.side())?;
        Some(GutterSpot {
            column,
            row,
            is_on_plus: in_column < plus_width(height),
        })
    }

    pub(super) fn hover_gutter(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if event.pressed_button.is_some() {
            return;
        }
        let hovered = self
            .gutter_spot(event.position, window, cx)
            .map(|spot| (spot.column, spot.row));
        self.set_hovered_gutter(hovered, cx);
    }

    pub(super) fn set_hovered_gutter(
        &mut self,
        hovered: Option<(SelectedColumn, usize)>,
        cx: &mut Context<FileTab>,
    ) {
        if self.gutter.hovered != hovered {
            self.gutter.hovered = hovered;
            cx.notify();
        }
    }

    /// Whether the press was on a +, which a click on a line number is not.
    pub(super) fn press_gutter(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<FileTab>,
    ) -> bool {
        let spot = self.gutter_spot(position, window, cx);
        let Some(spot) = spot.filter(|spot| spot.is_on_plus) else {
            return false;
        };
        self.gutter.drag = Some(GutterDrag {
            column: spot.column,
            start: spot.row,
            end: spot.row,
        });
        cx.notify();
        true
    }

    pub(super) fn drag_gutter(&mut self, y: Pixels, cx: &mut Context<FileTab>) {
        let row = self.row_at(y, cx);
        if let (Some(drag), Some(row)) = (&mut self.gutter.drag, row)
            && drag.end != row
        {
            drag.end = row;
            cx.notify();
        }
    }

    pub(super) fn release_gutter(&mut self, window: &mut Window, cx: &mut Context<FileTab>) {
        let Some(drag) = self.gutter.drag.take() else {
            return;
        };
        cx.notify();
        self.comment_on_rows(drag.column, drag.start, drag.end, window, cx);
    }

    pub(super) fn comment_on_rows(
        &mut self,
        column: SelectedColumn,
        start: usize,
        end: usize,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let selection = column_rows(rows, column)
            .and_then(|drawn| line_selection(drawn, start, end, column.side()));
        if let Some(selection) = selection {
            let path = self.path.clone();
            self.write_comment(selection, &path, window, cx);
        }
    }

    /// The rows Comment on Lines… writes on: those the selection reaches into.
    fn rows_to_comment_on(&self, cx: &App) -> Option<(SelectedColumn, usize, usize)> {
        let selection = self.shown_selection(cx)?;
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let drawn = column_rows(rows, selection.column)?;
        let touched = selection.touched_rows(drawn.len())?;
        let (start, end) = (*touched.start(), *touched.end());
        line_selection(drawn, start, end, selection.column.side())?;
        Some((selection.column, start, end))
    }

    /// The way to a comment without the gutter's +.
    pub(super) fn comment_items(&self, cx: &Context<FileTab>) -> Vec<ContextMenuItem> {
        let Some((column, start, end)) = self.rows_to_comment_on(cx) else {
            return Vec::new();
        };
        let comment = cx.listener(move |view: &mut FileTab, _: &ClickEvent, window, cx| {
            view.text_menu = None;
            view.comment_on_rows(column, start, end, window, cx);
            cx.notify();
        });
        vec![
            ContextMenuItem::new(t!("review-comment-on-lines"), comment),
            ContextMenuItem::Separator,
        ]
    }
}
