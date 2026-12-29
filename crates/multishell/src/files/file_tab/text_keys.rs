//! The keys as a file tab answers them: they scroll its rows, and with Shift grow its selection.

use gpui::{App, Context, Window, point, px};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::metrics::rows_per_page;

use super::super::diff::caret_movement::grown_by_a_key;
use super::super::diff::rows_column::{RowsColumn, column_rows};
use super::super::diff::text_selection::{TextPoint, TextSelection};
use super::super::drag_selecting::DragSelecting;
use super::super::file_reads::shows_split;
use super::super::file_row_height;
use super::super::shortcuts::{GrowSelection, ScrollText};
use super::super::sideways_scroll::TextToShow;
use super::FileTab;

impl FileTab {
    fn page_rows(&self, cx: &App) -> usize {
        let height = self.rows_scroll().bounds().size.height;
        rows_per_page(f32::from(height), file_row_height(cx))
    }

    /// Down for a positive distance, stopping at either end.
    pub(super) fn scroll_rows_by(&self, distance: f32) {
        let handle = self.rows_scroll();
        let (offset, furthest) = (handle.offset(), handle.max_offset());
        let y = (f32::from(offset.y) - distance).clamp(-f32::from(furthest.y), 0.0);
        handle.set_offset(point(offset.x, px(y)));
    }

    pub(super) fn scroll_text(
        &mut self,
        action: &ScrollText,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        if self.shows_page(cx) {
            return;
        }
        let height = file_row_height(cx);
        let distance = action.stride.scroll_distance(height, self.page_rows(cx));
        self.scroll_rows_by(match action.direction {
            CycleDirection::Next => distance,
            CycleDirection::Previous => -distance,
        });
        cx.notify();
    }

    /// From the selection's caret, or with nothing selected, the first row in view.
    pub(super) fn grow_selection(
        &mut self,
        action: &GrowSelection,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        let Some(rows) = self.rows() else {
            return;
        };
        if self.shows_page(cx) {
            return;
        }
        let selection = self.shown_selection(cx).cloned().unwrap_or_else(|| {
            let top = TextPoint {
                row: self.rows_in_view(cx).start,
                offset: 0,
            };
            TextSelection::of(RowsColumn::searched(shows_split(rows, cx)), top..top)
        });
        let Some(drawn) = column_rows(rows, selection.column) else {
            return;
        };
        let shown: Vec<usize> = (0..drawn.len()).collect();
        let page = self.page_rows(cx);
        let (grown, caret) = grown_by_a_key(
            &selection,
            action.stride,
            action.direction,
            drawn,
            &shown,
            self.last_caret,
            page,
        );
        self.select(grown, cx);
        self.last_caret = Some(caret);
        self.show_text(TextToShow::caret(selection.column, caret.point));
        self.write_selection_clipboard(cx);
        cx.notify();
    }
}
