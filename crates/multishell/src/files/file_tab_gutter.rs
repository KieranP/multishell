//! Starting a comment from a file tab's gutter: the + on the row under the
//! pointer, a press on it, and a drag from it over the lines to write on.

use gpui::{App, Context, MouseMoveEvent, Pixels, Point, Window, px};

use super::diff::row_gaps::Slot;
use super::diff::text_selection::{SelectedColumn, column_rows, numbering};
use super::diff_view::{VERTICAL_INSET, gutter_width, row_height};
use super::drag_selecting::GutterDragging;
use super::file_font;
use super::file_reads::shows_split;
use super::file_tab::{FileTab, Shown};
use super::review::{GutterSpot, HostsReviewCards, LineSelection, gutter_at, line_selection};
use super::text_measuring::measured_width;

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
        let bounds = self.list.0.borrow().base_handle.bounds();
        if !bounds.contains(&position) {
            return None;
        }
        let (font, size) = file_font(cx);
        let height = row_height(size);
        let digit_width = measured_width(window, &font, size, "0");
        let (column, is_on_plus) = gutter_at(
            f32::from(position.x - bounds.origin.x),
            f32::from(bounds.size.width),
            is_split,
            height,
            |column| {
                let drawn = column_rows(rows, column)?;
                Some(gutter_width(drawn, numbering(column), digit_width, height))
            },
        )?;
        let drawn = column_rows(rows, column)?;
        let row = self
            .row_at(position.y, cx)
            .filter(|row| *row < drawn.len())?;
        line_selection(drawn, row, row, column.side())?;
        Some(GutterSpot {
            column,
            row,
            is_on_plus,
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
        let spot = self.gutter_spot(event.position, window, cx);
        self.gutter_lit_at = self.scrolled_to();
        if self.gutter.hover(spot) {
            cx.notify();
        }
    }

    /// GPUI holds an offset past either end until the list is laid out.
    fn scrolled_to(&self) -> Pixels {
        let handle = &self.list.0.borrow().base_handle;
        handle.offset().y.clamp(-handle.max_offset().y, px(0.0))
    }

    /// Another row is under a pointer that kept still, which GPUI tells of no move.
    pub(super) fn forget_scrolled_gutter(&mut self) {
        if self.gutter_lit_at != self.scrolled_to() {
            self.gutter.hover(None);
        }
    }

    pub(super) fn leave_gutter(&mut self, cx: &mut Context<FileTab>) {
        if self.gutter.hover(None) {
            cx.notify();
        }
    }

    pub(super) fn press_gutter(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<FileTab>,
    ) -> bool {
        let spot = self.gutter_spot(position, window, cx);
        let is_pressed = spot.is_some_and(|spot| self.gutter.press(spot));
        if is_pressed {
            cx.notify();
        }
        is_pressed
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
}

impl GutterDragging for FileTab {
    fn is_dragging_gutter(&self) -> bool {
        self.gutter.drag.is_some()
    }

    fn drag_gutter(&mut self, y: Pixels, cx: &mut Context<FileTab>) {
        let row = self.row_at(y, cx);
        if row.is_some_and(|row| self.gutter.drag_to(row)) {
            cx.notify();
        }
    }

    fn release_gutter(&mut self, window: &mut Window, cx: &mut Context<FileTab>) {
        let Some(drag) = self.gutter.drag.take() else {
            return;
        };
        cx.notify();
        self.comment_on_rows(drag.column, drag.start, drag.end, window, cx);
    }

    fn forget_gutter(&mut self) {
        self.gutter.drag = None;
    }

    /// What Comment on Lines… writes on: the lines the selection reaches into.
    fn lines_to_comment_on(&self, cx: &App) -> Option<(LineSelection, String)> {
        let selection = self.shown_selection(cx)?;
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let drawn = column_rows(rows, selection.column)?;
        let touched = selection.touched_rows(drawn.len())?;
        let (start, end) = (*touched.start(), *touched.end());
        let lines = line_selection(drawn, start, end, selection.column.side())?;
        Some((lines, self.path.clone()))
    }
}
