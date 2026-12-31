//! A file tab's selection by pointer and keys, kept across a re-read and moved by find.
//! text_selection decides; see docs/design/files/file-tabs.md.

use gpui::{App, Context, MouseDownEvent, Pixels, Point, Window};
use multishell_ui::autoscroll::side_past;

use super::super::diff::diff_rows::FileRows;
use super::super::diff::row_gaps::Slot;
use super::super::diff::rows_column::{RowsColumn, column_rows, text_x};
use super::super::diff::text_selection::{TextPoint, TextSelection, copied_text, point_at};
use super::super::diff_view::{VERTICAL_INSET, row_height};
use super::super::drag_selecting::{DragSelecting, SelectionPointer, offset_at_x};
use super::super::file_reads::shows_split;
use super::super::sideways_scroll::TextToShow;
use super::super::text_menu::TextMenu;
use super::super::{file_font, file_row_height};
use super::FileTab;

impl FileTab {
    /// The user's, or find's: one off the stepped change lets go of its box,
    /// as the next step counts from here.
    pub(super) fn select(&mut self, selection: TextSelection, cx: &App) {
        let row = selection.range.start.row;
        self.selection = Some(selection);
        if self
            .stepped_rows(cx)
            .is_some_and(|boxed| !boxed.contains(&row))
        {
            self.stepped = None;
        }
    }

    /// The selection the layout draws: one made in Split is let go in Unified.
    pub(super) fn shown_selection(&self, cx: &App) -> Option<&TextSelection> {
        let rows = self.rows()?;
        let selection = self.selection.as_ref()?;
        (selection.column.is_split() == shows_split(rows, cx)).then_some(selection)
    }

    /// The column and place under `position`; in `column` where given, as a
    /// drag keeps to the side it began on.
    fn pointed(
        &mut self,
        position: Point<Pixels>,
        column: Option<RowsColumn>,
        window: &Window,
        cx: &App,
    ) -> Option<(RowsColumn, TextPoint)> {
        let rows = self.rows()?.clone();
        let is_split = shows_split(&rows, cx);
        let bounds = self.rows_scroll().bounds();
        let width = f32::from(bounds.size.width);
        let x = f32::from(position.x - bounds.origin.x);
        let column = column.unwrap_or_else(|| RowsColumn::under(x, width, is_split));
        let drawn = column_rows(&rows, column)?;
        let (font, size) = file_font(cx);
        let height = row_height(size);
        let gutter = self
            .measure_columns(window, cx)?
            .gutter_width(column.index())
            .unwrap_or(0.0);
        let on_text = text_x(x, column, width, gutter, self.offset_x);
        let down = self.distance_down_the_rows(position.y);
        let place = point_at(drawn, self.y_without_gaps(down, height), height, |text| {
            offset_at_x(window, &font, size, text, on_text)
        });
        Some((column, place))
    }

    /// Negative above the first row.
    pub(super) fn distance_down_the_rows(&self, y: Pixels) -> f32 {
        let handle = self.rows_scroll();
        f32::from(y - handle.bounds().origin.y - handle.offset().y) - VERTICAL_INSET
    }

    /// Over a card's gap, the end of the row it is under.
    fn y_without_gaps(&self, y: f32, row_height: f32) -> f32 {
        let slot = (y.max(0.0) / row_height).floor();
        match self.cards.gaps.at(slot as usize) {
            _ if y < 0.0 => y,
            Slot::Row(row) => y - (slot - row as f32) * row_height,
            Slot::Gap { after_row, .. } => after_row as f32 * row_height + row_height / 2.0,
        }
    }

    /// One click places, two take a word, three a line; Shift grows the
    /// selection in the same column instead.
    pub(super) fn press_rows(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        window.focus(&self.focus_handle, cx);
        if self.press_gutter(event.position, window, cx) {
            return;
        }
        let Some(rows) = self.rows().cloned() else {
            return;
        };
        let Some((column, place)) = self.pointed(event.position, None, window, cx) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, column) else {
            return;
        };
        let held = self.shown_selection(cx);
        let selection = TextSelection::for_press(held, column, drawn, place, event);
        self.select(selection, cx);
        self.pointer.is_selecting = true;
        self.pointer.position = Some(event.position);
        cx.notify();
    }

    /// A right click, which opens the text's menu on what it fell on.
    pub(super) fn press_for_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        window.focus(&self.focus_handle, cx);
        let (Some((column, place)), Some(rows)) =
            (self.pointed(event.position, None, window, cx), self.rows())
        else {
            return;
        };
        let Some(drawn) = column_rows(rows, column) else {
            return;
        };
        let held = self.shown_selection(cx);
        let selection = TextSelection::for_menu(held, column, drawn, place);
        self.select(selection, cx);
        self.text_menu = Some(event.position);
        cx.notify();
    }

    /// Right for a positive distance, stopping at either end; whether it moved.
    pub(super) fn scroll_sideways_by(&mut self, distance: f32) -> bool {
        let furthest = self
            .measured_columns
            .as_ref()
            .map_or(0.0, |measured| measured.furthest_offset_x(self.width));
        let offset_x = (self.offset_x + distance).clamp(0.0, furthest);
        std::mem::replace(&mut self.offset_x, offset_x) != offset_x
    }

    /// The whole of the column selected in, else the one find searches.
    pub(super) fn select_all(&mut self, cx: &mut Context<FileTab>) {
        let Some(rows) = self.rows() else {
            return;
        };
        if self.shows_page(cx) {
            return;
        }
        let column = self.shown_selection(cx).map_or_else(
            || RowsColumn::searched(shows_split(rows, cx)),
            |selection| selection.column,
        );
        let Some(drawn) = column_rows(rows, column) else {
            return;
        };
        let selection = TextSelection::all(column, drawn);
        self.select(selection, cx);
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    /// Find's chosen match comes into view and becomes the selection, so Copy
    /// takes what find chose.
    pub(super) fn show_found_match(&mut self, cx: &App) {
        if self.finds_in_page {
            return self.scroll_page_to_found_match();
        }
        let (Some(rows), Some(found)) = (self.rows(), self.find.selected_match()) else {
            return;
        };
        let found = found.clone();
        let column = RowsColumn::searched(shows_split(rows, cx));
        let at = |offset| TextPoint {
            row: found.at,
            offset,
        };
        let range = at(found.range.start)..at(found.range.end);
        self.select(TextSelection::of(column, range), cx);
        self.show_text(TextToShow {
            column,
            row: found.at,
            range: found.range,
        });
    }

    /// After a re-read, the selection on the same rows, or none once they changed.
    pub(super) fn carry_selection(&mut self, previous: Option<&FileRows>) {
        let Some(selection) = self.selection.take() else {
            return;
        };
        let (Some(previous), Some(rows)) = (previous, self.rows()) else {
            return;
        };
        let (Some(before), Some(after)) = (
            column_rows(previous, selection.column),
            column_rows(rows, selection.column),
        ) else {
            return;
        };
        self.selection = selection.carried(before, after);
    }

    /// What was selected in one layout is gone for good once the tab shows the other.
    pub(super) fn drop_selection_of_other_layout(&mut self, cx: &App) {
        if self.selection.is_some() && self.shown_selection(cx).is_none() {
            self.drop_selection();
        }
    }

    /// A hidden tab lets go of its rows, and so of what was selected in them.
    pub(super) fn drop_selection(&mut self) {
        self.selection = None;
        self.pointer = SelectionPointer::default();
        self.text_to_show = None;
    }
}

impl DragSelecting for FileTab {
    fn pointer(&self) -> &SelectionPointer {
        &self.pointer
    }

    fn pointer_mut(&mut self) -> &mut SelectionPointer {
        &mut self.pointer
    }

    fn selected_text(&self, cx: &App) -> Option<String> {
        let selection = self.shown_selection(cx).filter(|it| !it.is_empty())?;
        let rows = self.rows()?;
        Some(copied_text(column_rows(rows, selection.column)?, selection))
    }

    fn extend_to_pointer(&mut self, window: &Window, cx: &App) {
        let (Some(position), Some(column)) = (
            self.pointer.position,
            self.selection.as_ref().map(|it| it.column),
        ) else {
            return;
        };
        let Some((_, place)) = self.pointed(position, Some(column), window, cx) else {
            return;
        };
        let (Some(selection), Some(rows)) = (&self.selection, self.rows()) else {
            return;
        };
        let Some(drawn) = column_rows(rows, selection.column) else {
            return;
        };
        let extended = selection.extended(drawn, place);
        self.select(extended, cx);
    }

    fn autoscroll_directions(&self) -> (i32, i32) {
        let (Some(position), Some(selection), Some(measured)) = (
            self.pointer.position,
            &self.selection,
            &self.measured_columns,
        ) else {
            return (0, 0);
        };
        let bounds = self.rows_scroll().bounds();
        let sideways = measured.autoscroll_side(
            selection.column,
            f32::from(position.x - bounds.left()),
            f32::from(bounds.size.width),
        );
        let rows = side_past(
            f32::from(position.y),
            f32::from(bounds.top()),
            f32::from(bounds.bottom()),
        );
        (sideways, rows)
    }

    fn autoscroll_step(&mut self, window: &mut Window, cx: &mut Context<FileTab>) {
        if !self.pointer.is_selecting {
            return;
        }
        let (sideways, rows) = self.autoscroll_directions();
        let step = file_row_height(cx);
        if !self.scroll_sideways_by(step * sideways as f32) && rows == 0 {
            return;
        }
        self.scroll_rows_by(step * rows as f32);
        self.extend_to_pointer(window, cx);
        cx.notify();
    }

    fn opened_text_menu(&self) -> Option<TextMenu> {
        self.text_menu
    }

    fn text_menu_slot(&mut self) -> &mut Option<TextMenu> {
        &mut self.text_menu
    }
}
