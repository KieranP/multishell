//! A file tab's selection by pointer and keys, kept across a re-read and moved by find.
//! text_selection decides; see docs/design/files/file-tabs.md.

use gpui::{App, Context, MouseDownEvent, Pixels, Point, Window};
use multishell_ui::autoscroll::side_past;

use super::diff::diff_rows::FileRows;
use super::diff::row_gaps::Slot;
use super::diff::text_selection::{
    SelectedColumn, TextPoint, TextSelection, column_at, column_rows, copied_text, numbering,
    point_at, text_to_find, text_x,
};
use super::diff_view::{VERTICAL_INSET, gutter_width, row_height};
use super::drag_selecting::{DragSelecting, SelectionPointer, offset_at_x};
use super::file_font;
use super::file_reads::shows_split;
use super::file_tab::{FileTab, Shown};
use super::sideways_scroll::TextToShow;
use super::text_measuring::measured_width;
use super::text_menu::TextMenu;

/// The column find searches and Select All takes with nothing selected.
pub(super) fn searched_column(rows: &FileRows, cx: &App) -> SelectedColumn {
    if shows_split(rows, cx) {
        SelectedColumn::OnDisk
    } else {
        SelectedColumn::Unified
    }
}

impl FileTab {
    /// The selection the layout draws: one made in Split is let go in Unified.
    pub(super) fn shown_selection(&self, cx: &App) -> Option<&TextSelection> {
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let selection = self.selection.as_ref()?;
        (selection.column.is_split() == shows_split(rows, cx)).then_some(selection)
    }

    /// The column and place under `position`; in `column` where given, as a
    /// drag keeps to the side it began on.
    fn pointed(
        &self,
        position: Point<Pixels>,
        column: Option<SelectedColumn>,
        window: &Window,
        cx: &App,
    ) -> Option<(SelectedColumn, TextPoint)> {
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let is_split = shows_split(rows, cx);
        let count = if is_split { 2 } else { 1 };
        let (bounds, scrolled) = {
            let state = self.list.0.borrow();
            (state.base_handle.bounds(), state.base_handle.offset())
        };
        let width = f32::from(bounds.size.width);
        let x = f32::from(position.x - bounds.origin.x);
        let column =
            column.unwrap_or_else(|| SelectedColumn::at(column_at(x, width, count), is_split));
        let drawn = column_rows(rows, column)?;
        let (font, size) = file_font(cx);
        let height = row_height(size);
        let digit_width = measured_width(window, &font, size, "0");
        let gutter = gutter_width(drawn, numbering(column), digit_width, height);
        let on_text = text_x(x, column.index(), width, count, gutter, self.offset_x);
        let y = f32::from(position.y - bounds.origin.y - scrolled.y) - VERTICAL_INSET;
        let place = point_at(drawn, self.y_without_gaps(y, height), height, |text| {
            offset_at_x(window, &font, size, text, on_text)
        });
        Some((column, place))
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
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let rows = rows.clone();
        let Some((column, place)) = self.pointed(event.position, None, window, cx) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, column) else {
            return;
        };
        let grown = self
            .shown_selection(cx)
            .filter(|selection| event.modifiers.shift && selection.column == column)
            .map(|selection| selection.extended(drawn, place));
        let selection =
            grown.unwrap_or_else(|| TextSelection::press(column, drawn, place, event.click_count));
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
        let (Some((column, place)), Shown::Text(rows)) =
            (self.pointed(event.position, None, window, cx), &self.shown)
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

    pub(super) fn selected_text_to_find(&self, cx: &App) -> Option<String> {
        let selection = self.shown_selection(cx)?;
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        text_to_find(column_rows(rows, selection.column)?, selection)
    }

    /// Right for a positive distance, stopping at either end; whether it moved.
    fn scroll_sideways_by(&mut self, distance: f32) -> bool {
        let furthest = self
            .measured_columns
            .as_ref()
            .map_or(0.0, |measured| measured.furthest_offset_x(self.width));
        let offset_x = (self.offset_x + distance).clamp(0.0, furthest);
        std::mem::replace(&mut self.offset_x, offset_x) != offset_x
    }

    /// The whole of the column selected in, else the one find searches.
    pub(super) fn select_all(&mut self, cx: &mut Context<FileTab>) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        if self.shows_page(cx) {
            return;
        }
        let column = self
            .shown_selection(cx)
            .map_or_else(|| searched_column(rows, cx), |selection| selection.column);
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
        let (Shown::Text(rows), Some(found)) = (&self.shown, self.find.selected_match()) else {
            return;
        };
        let found = found.clone();
        let column = searched_column(rows, cx);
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
        let (Some(previous), Shown::Text(rows)) = (previous, &self.shown) else {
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
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        Some(copied_text(column_rows(rows, selection.column)?, selection))
    }

    fn extend_to_pointer(&mut self, window: &Window, cx: &App) {
        let (Some(position), Some(selection), Shown::Text(rows)) =
            (self.pointer.position, &self.selection, &self.shown)
        else {
            return;
        };
        let Some((_, place)) = self.pointed(position, Some(selection.column), window, cx) else {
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
        let bounds = self.list.0.borrow().base_handle.bounds();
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
        let step = row_height(file_font(cx).1);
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
