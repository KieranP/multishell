//! Starting a comment from a file's gutter in the All changes tab. A drag
//! stays in its file and stops at a fold, so a comment quotes only lines shown.

use gpui::{App, Context, ListOffset, MouseMoveEvent, Pixels, Point, Window};

use super::super::all_changes_view::rows_across;
use super::super::diff::text_selection::{SelectedColumn, column_rows};
use super::super::diff_view::row_height;
use super::super::drag_selecting::GutterDragging;
use super::super::file_font;
use super::super::review::{
    GutterMark, GutterPointer, GutterSpot, HostsReviewCards, LineSelection, gutter_at,
    line_selection,
};
use super::selection::shown_rows;
use super::{AllChangesTab, Item};

/// The pointer over one file's gutter, each file numbering its own rows.
#[derive(Default)]
pub(super) struct FileGutter {
    path: String,
    pointer: GutterPointer,
    /// Where the list was scrolled to as the pointer lit a row.
    lit_at: ListOffset,
}

/// The furthest row from `start` towards `end` with none folded between.
fn row_before_a_fold(shown: &[usize], start: usize, end: usize) -> usize {
    let is_shown = |row: &usize| shown.binary_search(row).is_ok();
    let reached = if start <= end {
        (start..=end).take_while(is_shown).last()
    } else {
        (end..=start).rev().take_while(is_shown).last()
    };
    reached.unwrap_or(start)
}

impl AllChangesTab {
    /// `None` over anything but a row: a header, a fold or a card.
    fn row_at(&self, y: Pixels) -> Option<(usize, usize)> {
        let item = self.item_at(y);
        let bounds = self.list.bounds_for_item(item)?;
        match self.items.get(item) {
            Some(Item::Row { file, row }) if y >= bounds.top() && y < bounds.bottom() => {
                Some((*file, *row))
            }
            _ => None,
        }
    }

    fn gutter_spot(
        &self,
        position: Point<Pixels>,
        cx: &Context<AllChangesTab>,
    ) -> Option<(String, GutterSpot)> {
        let (file, row) = self.row_at(position.y)?;
        let path = &self.files.get(file)?.change.path;
        let columns = &self.column_cache.get(path)?.columns;
        let (left, width) = rows_across(self.list.viewport_bounds());
        let x = f32::from(position.x) - left;
        if x < 0.0 {
            return None;
        }
        let (column, is_on_plus) = gutter_at(
            x,
            width,
            self.searched_column(file)?.is_split(),
            row_height(file_font(cx).1),
            |column| Some(columns.get(column.index())?.gutter_width),
        )?;
        let drawn = column_rows(self.file_rows(file)?, column)?;
        line_selection(drawn, row, row, column.side())?;
        let spot = GutterSpot {
            column,
            row,
            is_on_plus,
        };
        Some((path.clone(), spot))
    }

    pub(in crate::files) fn gutter_mark(&self, path: &str, column: SelectedColumn) -> GutterMark {
        if self.gutter.path == path {
            self.gutter.pointer.mark_in(column)
        } else {
            GutterMark::default()
        }
    }

    /// For a read of `path`: the pointer's row numbers are of the text before it.
    pub(super) fn forget_gutter_of(&mut self, path: &str) {
        if self.gutter.path == path {
            self.forget_gutter();
        }
    }

    pub(in crate::files) fn hover_gutter(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        if event.pressed_button.is_some() {
            return;
        }
        let spot = self.gutter_spot(event.position, cx);
        self.gutter.lit_at = self.list.logical_scroll_top();
        self.hover(spot, cx);
    }

    /// Another row is under a pointer that kept still, which GPUI tells of no move.
    pub(in crate::files) fn forget_scrolled_gutter(&mut self) {
        if self.gutter.lit_at != self.list.logical_scroll_top() {
            self.gutter.pointer.hover(None);
        }
    }

    pub(in crate::files) fn leave_gutter(&mut self, cx: &mut Context<AllChangesTab>) {
        self.hover(None, cx);
    }

    fn hover(&mut self, spot: Option<(String, GutterSpot)>, cx: &mut Context<AllChangesTab>) {
        let (path, spot) = match spot {
            Some((path, spot)) => (path, Some(spot)),
            None => (self.gutter.path.clone(), None),
        };
        let is_other_file = std::mem::replace(&mut self.gutter.path, path) != self.gutter.path;
        if self.gutter.pointer.hover(spot) || is_other_file {
            cx.notify();
        }
    }

    pub(super) fn press_gutter(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<AllChangesTab>,
    ) -> bool {
        let Some((path, spot)) = self.gutter_spot(position, cx) else {
            return false;
        };
        self.gutter.path = path;
        let is_pressed = self.gutter.pointer.press(spot);
        if is_pressed {
            cx.notify();
        }
        is_pressed
    }
}

impl GutterDragging for AllChangesTab {
    fn is_dragging_gutter(&self) -> bool {
        self.gutter.pointer.drag.is_some()
    }

    fn drag_gutter(&mut self, y: Pixels, cx: &mut Context<AllChangesTab>) {
        let row = self.gutter.pointer.drag.and_then(|drag| {
            let file = self.file_of(&self.gutter.path)?;
            let pointed = self.nearest_row_in(file, y)?;
            let shown = shown_rows(&self.items, file);
            Some(row_before_a_fold(&shown, drag.start, pointed))
        });
        if row.is_some_and(|row| self.gutter.pointer.drag_to(row)) {
            cx.notify();
        }
    }

    fn release_gutter(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let Some(drag) = self.gutter.pointer.drag.take() else {
            return;
        };
        cx.notify();
        let path = self.gutter.path.clone();
        let lines = self.rows_of(&path).and_then(|rows| {
            let drawn = column_rows(&rows, drag.column)?;
            line_selection(drawn, drag.start, drag.end, drag.column.side())
        });
        if let Some(lines) = lines {
            self.write_comment(lines, &path, window, cx);
        }
    }

    fn forget_gutter(&mut self) {
        self.gutter = FileGutter::default();
    }

    /// What Comment on Lines… writes on: the lines the selection reaches into,
    /// up to the first fold it crosses.
    fn lines_to_comment_on(&self, _: &App) -> Option<(LineSelection, String)> {
        let (file, selection) = self.drawn_selection()?;
        let drawn = column_rows(self.file_rows(file)?, selection.column)?;
        let touched = selection.touched_rows(drawn.len())?;
        let shown = shown_rows(&self.items, file);
        let start = *shown.iter().find(|row| touched.contains(row))?;
        let end = row_before_a_fold(&shown, start, *touched.end());
        let lines = line_selection(drawn, start, end, selection.column.side())?;
        Some((lines, self.files.get(file)?.change.path.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_either_way_stops_at_the_fold_it_meets() {
        let shown = [0, 1, 2, 3, 17, 18, 19];

        assert_eq!(row_before_a_fold(&shown, 2, 18), 3);
        assert_eq!(row_before_a_fold(&shown, 18, 2), 17);
        assert_eq!(row_before_a_fold(&shown, 1, 3), 3);
        assert_eq!(row_before_a_fold(&shown, 19, 19), 19);
    }
}
