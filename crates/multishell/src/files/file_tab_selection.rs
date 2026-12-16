//! A file tab's selection by pointer and keys, kept across a re-read and moved by find.
//! text_selection decides; see Docs/design/files/file-tabs.md.

use gpui::{
    AnyElement, App, Context, DispatchPhase, Entity, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, SharedString, Task, Window,
};

use multishell_core::model::review_comment::DiffSide;

use super::diff_rows::{DiffRow, FileRows};
use super::diff_view::{VERTICAL_INSET, gutter_width, row_height};
use super::file_font;
use super::file_tab::{FileTab, Shown, shows_split};
use super::file_tab_view::{measured_width, shaped_line};
use super::review::comment_items;
use super::row_gaps::Slot;
use super::sideways_scroll::TextToShow;
use super::text_menu::{TextMenu, text_menu, text_menu_items};
use super::text_selection::{
    SelectedColumn, TextPoint, TextSelection, column_at, copied_text, nearest_offset, point_at,
    side_past, text_to_find, text_x,
};
use crate::clipboard::copy_text;
use crate::metrics::Metrics;
use crate::platform::selection_clipboard;
use crate::terminal::AUTOSCROLL_INTERVAL;
use crate::theme::Theme;

/// The pointer's part in a selection under way.
#[derive(Default)]
pub(crate) struct SelectionPointer {
    pub(super) is_selecting: bool,
    /// Where it last was in the window, for the next autoscroll step.
    pub(super) position: Option<Point<Pixels>>,
    pub(super) autoscroll: Option<Task<()>>,
}

/// A column's rows, `None` where the read has no split.
pub(super) fn column_rows(rows: &FileRows, column: SelectedColumn) -> Option<&[DiffRow]> {
    match column {
        SelectedColumn::Unified => Some(&rows.unified),
        SelectedColumn::Committed => rows.split.as_ref().map(|split| split.committed.as_slice()),
        SelectedColumn::OnDisk => rows.split.as_ref().map(|split| split.on_disk.as_slice()),
    }
}

/// The column find searches and Select All takes with nothing selected.
pub(super) fn searched_column(rows: &FileRows, cx: &App) -> SelectedColumn {
    if shows_split(rows, cx) {
        SelectedColumn::OnDisk
    } else {
        SelectedColumn::Unified
    }
}

/// Whose numbers the column's gutter shows.
pub(super) fn numbering(column: SelectedColumn) -> DiffSide {
    column.side().unwrap_or(DiffSide::OnDisk)
}

/// The place between glyphs of `text`, drawn in the file font, nearest `x`.
pub(super) fn offset_at_x(
    window: &Window,
    family: &SharedString,
    size: f32,
    text: &str,
    x: f32,
) -> usize {
    let line = shaped_line(window, family, size, text);
    let glyph_starts: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    nearest_offset(&glyph_starts, (text.len(), f32::from(line.width)), x)
}

/// A view whose rows a drag selects in.
pub(super) trait DragSelecting: Sized + 'static {
    fn pointer(&self) -> &SelectionPointer;
    /// Whether a press in the rows is still held.
    fn is_dragging(&self) -> bool {
        self.pointer().is_selecting
    }
    fn drag_rows(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>);
    fn release_rows(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>);
}

/// Hears a drag and release anywhere in the window, so a drag begun in the
/// rows goes on past their edges.
pub(super) fn follow_drags<V: DragSelecting>(view: &Entity<V>, window: &mut Window) {
    let dragged = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && dragged.read(cx).is_dragging() {
            dragged.update(cx, |view, cx| view.drag_rows(event, window, cx));
        }
    });
    let released = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && released.read(cx).is_dragging() {
            released.update(cx, |view, cx| view.release_rows(event, window, cx));
        }
    });
}

impl DragSelecting for FileTab {
    fn pointer(&self) -> &SelectionPointer {
        &self.pointer
    }

    fn is_dragging(&self) -> bool {
        self.pointer.is_selecting || self.gutter.drag.is_some()
    }

    fn drag_rows(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A release the tab never heard, as when it was not drawn, ends the drag here.
        if event.pressed_button != Some(MouseButton::Left) {
            self.gutter.drag = None;
            self.end_selecting(cx);
            return;
        }
        if self.gutter.drag.is_some() {
            return self.drag_gutter(event.position.y, cx);
        }
        self.pointer.position = Some(event.position);
        self.extend_to_pointer(window, cx);
        self.follow_autoscroll(window, cx);
        cx.notify();
    }

    fn release_rows(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        if self.gutter.drag.is_some() {
            self.release_gutter(window, cx);
        } else {
            self.end_selecting(cx);
        }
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
        let (family, size) = file_font(cx);
        let height = row_height(size);
        let digit_width = measured_width(window, &family, size, "0");
        let gutter = gutter_width(drawn, numbering(column), digit_width, height);
        let on_text = text_x(x, column.index(), width, count, gutter, self.offset_x);
        let y = f32::from(position.y - bounds.origin.y - scrolled.y) - VERTICAL_INSET;
        let place = point_at(drawn, self.y_without_gaps(y, height), height, |text| {
            offset_at_x(window, &family, size, text, on_text)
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

    /// Linux's selection clipboard takes what a drag selected, as its text
    /// views do; a Mac has none.
    fn end_selecting(&mut self, cx: &mut Context<FileTab>) {
        self.pointer = SelectionPointer::default();
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    pub(super) fn write_selection_clipboard(&self, cx: &mut Context<FileTab>) {
        if let Some(text) = self.selected_text(cx) {
            selection_clipboard::write(text, cx);
        }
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

    pub(super) fn open_text_menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<FileTab>,
    ) -> Option<AnyElement> {
        let menu_of: fn(&mut FileTab) -> &mut Option<TextMenu> = |view| &mut view.text_menu;
        let can_copy = self.selected_text(cx).is_some();
        let mut items = comment_items(self.lines_to_comment_on(cx), menu_of, cx);
        items.extend(text_menu_items(
            can_copy,
            FileTab::copy_selection,
            menu_of,
            cx,
        ));
        Some(text_menu(
            self.text_menu?,
            items,
            menu_of,
            theme,
            metrics,
            cx,
        ))
    }

    pub(super) fn selected_text_to_find(&self, cx: &App) -> Option<String> {
        let selection = self.shown_selection(cx)?;
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        text_to_find(column_rows(rows, selection.column)?, selection)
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

    /// Which way the drag scrolls the text sideways, and which way its rows.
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

    /// Right for a positive distance, stopping at either end; whether it moved.
    fn scroll_sideways_by(&mut self, distance: f32) -> bool {
        let furthest = self
            .measured_columns
            .as_ref()
            .map_or(0.0, |measured| measured.furthest_offset_x(self.width));
        let offset_x = (self.offset_x + distance).clamp(0.0, furthest);
        std::mem::replace(&mut self.offset_x, offset_x) != offset_x
    }

    fn follow_autoscroll(&mut self, window: &mut Window, cx: &mut Context<FileTab>) {
        if self.autoscroll_directions() == (0, 0) {
            self.pointer.autoscroll = None;
            return;
        }
        if self.pointer.autoscroll.is_some() {
            return;
        }
        self.pointer.autoscroll = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(AUTOSCROLL_INTERVAL).await;
                if view
                    .update_in(cx, |view, window, cx| view.autoscroll_step(window, cx))
                    .is_err()
                {
                    return;
                }
            }
        }));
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

    fn selected_text(&self, cx: &App) -> Option<String> {
        let selection = self.shown_selection(cx).filter(|it| !it.is_empty())?;
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        Some(copied_text(column_rows(rows, selection.column)?, selection))
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<FileTab>) {
        if let Some(text) = self.selected_text(cx) {
            copy_text(text, cx);
        }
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
    /// takes what find chose, as Swift's text view did.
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
            row: found.row,
            offset,
        };
        let range = at(found.range.start)..at(found.range.end);
        self.select(TextSelection::of(column, range), cx);
        self.show_text(TextToShow {
            column,
            row: found.row,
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

    /// A hidden tab lets go of its rows, and so of what was selected in them.
    pub(super) fn drop_selection(&mut self) {
        self.selection = None;
        self.pointer = SelectionPointer::default();
        self.text_to_show = None;
    }
}
