//! Selection and Copy in the All changes tab: a selection lies in one file's
//! column, and Copy takes only the rows shown. text_selection decides; see
//! Docs/design/files/all-changes-tab.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Window, px,
};

use super::super::all_changes_view::rows_across;
use super::super::diff_rows::{DiffRow, FileRows};
use super::super::diff_view::row_height;
use super::super::file_font;
use super::super::file_tab_selection::{DragSelecting, SelectionPointer, column_rows, offset_at_x};
use super::super::review::comment_items;
use super::super::text_menu::{TextMenu, text_menu, text_menu_items};
use super::super::text_selection::{
    SelectedColumn, TextPoint, TextSelection, column_at, copied_text, side_past, text_to_find,
    text_x,
};
use super::{AllChangesTab, Content, Item};
use crate::metrics::Metrics;
use crate::platform::selection_clipboard;
use crate::terminal::AUTOSCROLL_INTERVAL;
use crate::theme::Theme;

/// A selection and the file it lies in, each file being its own text.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileSelection {
    pub(super) path: String,
    pub(super) selection: TextSelection,
}

/// Where a pointer lands in a file's rows: across a row, or at the start or
/// end of one, held to the file it began in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    Across(usize),
    Before(usize),
    After(usize),
}

/// The items of `file`, its header to its bottom; items lie in file order.
pub(super) fn file_items(items: &[Item], file: usize) -> Range<usize> {
    items.partition_point(|item| item.file() < file)
        ..items.partition_point(|item| item.file() <= file)
}

/// The rows of `file` the items show, in order.
pub(super) fn shown_rows(items: &[Item], file: usize) -> Vec<usize> {
    items
        .get(file_items(items, file))
        .unwrap_or_default()
        .iter()
        .filter_map(|item| match item {
            Item::Row { row, .. } => Some(*row),
            _ => None,
        })
        .collect()
}

/// Where a pointer over item `pointed` lands in `file`: past the file's
/// items, at its first or last row shown; on a fold, at the row after it.
fn landing(items: &[Item], pointed: usize, file: usize) -> Option<Landing> {
    let shown = shown_rows(items, file);
    let (first, last) = (*shown.first()?, *shown.last()?);
    let own = file_items(items, file);
    Some(match items.get(pointed) {
        _ if pointed < own.start => Landing::Before(first),
        _ if pointed >= own.end => Landing::After(last),
        Some(Item::Row { row, .. }) => Landing::Across(*row),
        Some(Item::Fold { rows, .. }) if rows.end <= last => Landing::Before(rows.end),
        Some(Item::Header { .. }) => Landing::Before(first),
        Some(Item::Cards { after_row, .. }) => Landing::After(*after_row),
        _ => Landing::After(last),
    })
}

/// `point` among the rows shown: one in a folded row moves to the next row
/// shown, or past the last to its end.
fn onto_shown(point: TextPoint, shown: &[usize], drawn: &[DiffRow]) -> TextPoint {
    let index = shown.partition_point(|row| *row < point.row);
    match shown.get(index) {
        Some(row) if *row == point.row => TextPoint {
            row: index,
            offset: point.offset,
        },
        Some(_) => TextPoint {
            row: index,
            offset: 0,
        },
        None => TextPoint {
            row: drawn.len().saturating_sub(1),
            offset: drawn.last().map_or(0, |row| row.text.len()),
        },
    }
}

/// What Copy takes of `selection` over a column's `rows`, `shown` being the
/// rows drawn: a folded row is left out, as the list does not show it.
fn shown_text(rows: &[DiffRow], shown: &[usize], selection: &TextSelection) -> String {
    let drawn: Vec<DiffRow> = shown
        .iter()
        .filter_map(|row| rows.get(*row).cloned())
        .collect();
    let range = &selection.range;
    let onto = onto_shown(range.start, shown, &drawn)..onto_shown(range.end, shown, &drawn);
    copied_text(&drawn, &TextSelection::of(selection.column, onto))
}

impl AllChangesTab {
    pub(super) fn file_rows(&self, file: usize) -> Option<&Arc<FileRows>> {
        match &self.files.get(file)?.content {
            Content::Rows(rows) => Some(rows),
            Content::Unread | Content::Notice(_) => None,
        }
    }

    pub(super) fn file_of(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|file| file.change.path == path)
    }

    /// The column find searches and Select All takes with nothing selected.
    pub(super) fn searched_column(&self, file: usize) -> Option<SelectedColumn> {
        let rows = self.file_rows(file)?;
        Some(if self.shows_split && rows.offers_split() {
            SelectedColumn::OnDisk
        } else {
            SelectedColumn::Unified
        })
    }

    /// The selection the layout draws, and its file: one made in Split is let
    /// go in Unified.
    pub(crate) fn drawn_selection(&self) -> Option<(usize, &TextSelection)> {
        let held = self.selection.as_ref()?;
        let file = self.file_of(&held.path)?;
        let is_split = self.searched_column(file)?.is_split();
        (held.selection.column.is_split() == is_split).then_some((file, &held.selection))
    }

    /// The first item laid out at or past `y`; above the list, its top item,
    /// and below it, the last laid out.
    pub(super) fn item_at(&self, y: Pixels) -> usize {
        let top = self.list.logical_scroll_top().item_ix;
        let mut last = top;
        for index in top..self.items.len() {
            let Some(bounds) = self.list.bounds_for_item(index) else {
                break;
            };
            if y < bounds.bottom() {
                return index;
            }
            last = index;
        }
        last
    }

    /// The row of `file` a pointer at `y` is on, or the nearest of those shown.
    pub(super) fn nearest_row_in(&self, file: usize, y: Pixels) -> Option<usize> {
        landing(&self.items, self.item_at(y), file).map(|landing| match landing {
            Landing::Across(row) | Landing::Before(row) | Landing::After(row) => row,
        })
    }

    /// The column and place under `position` in `file`; in `column` where
    /// given, as a drag keeps to the side it began on.
    fn pointed(
        &self,
        position: Point<Pixels>,
        file: usize,
        column: Option<SelectedColumn>,
        window: &Window,
        cx: &App,
    ) -> Option<(SelectedColumn, TextPoint)> {
        let rows = self.file_rows(file)?;
        let columns = &self
            .column_cache
            .get(&self.files.get(file)?.change.path)?
            .columns;
        let is_split = self.searched_column(file)?.is_split();
        let (left, width) = rows_across(self.list.viewport_bounds());
        let x = f32::from(position.x) - left;
        let column = column
            .unwrap_or_else(|| SelectedColumn::at(column_at(x, width, columns.len()), is_split));
        let drawn = column_rows(rows, column)?;
        let row_end = |row: usize| TextPoint {
            row,
            offset: drawn.get(row).map_or(0, |line| line.text.len()),
        };
        let place = match landing(&self.items, self.item_at(position.y), file)? {
            Landing::Before(row) => TextPoint { row, offset: 0 },
            Landing::After(row) => row_end(row),
            Landing::Across(row) => {
                let text = drawn.get(row).map_or("", |line| line.text.as_ref());
                let gutter = columns.get(column.index())?.gutter_width;
                let offset_x = self.offset_x(file, width);
                let on_text = text_x(x, column.index(), width, columns.len(), gutter, offset_x);
                let (family, size) = file_font(cx);
                TextPoint {
                    row,
                    offset: offset_at_x(window, &family, size, text, on_text).min(text.len()),
                }
            }
        };
        Some((column, place))
    }

    /// One click places, two take a word, three a line; Shift grows the
    /// selection in the same file and column instead.
    pub(crate) fn press_row(
        &mut self,
        item: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        window.focus(&self.focus_handle, cx);
        if self.press_gutter(event.position, cx) {
            return;
        }
        let Some(Item::Row { file, .. }) = self.items.get(item) else {
            return;
        };
        let file = *file;
        let Some((column, place)) = self.pointed(event.position, file, None, window, cx) else {
            return;
        };
        let (Some(rows), Some(path)) = (
            self.file_rows(file).cloned(),
            self.files.get(file).map(|file| file.change.path.clone()),
        ) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, column) else {
            return;
        };
        let grown = self
            .drawn_selection()
            .filter(|(held, selection)| {
                event.modifiers.shift && *held == file && selection.column == column
            })
            .map(|(_, selection)| selection.extended(drawn, place));
        let selection =
            grown.unwrap_or_else(|| TextSelection::press(column, drawn, place, event.click_count));
        self.select(FileSelection { path, selection });
        self.pointer.is_selecting = true;
        self.pointer.position = Some(event.position);
        cx.notify();
    }

    fn end_selecting(&mut self, cx: &mut Context<AllChangesTab>) {
        self.pointer = SelectionPointer::default();
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    pub(super) fn write_selection_clipboard(&self, cx: &mut Context<AllChangesTab>) {
        if let Some(text) = self.selected_text() {
            selection_clipboard::write(text, cx);
        }
    }

    /// A right click on item `item`, which opens the text's menu on what it
    /// fell on.
    pub(crate) fn press_for_menu(
        &mut self,
        item: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(Item::Row { file, .. }) = self.items.get(item) else {
            return;
        };
        let file = *file;
        let (Some((column, place)), Some(rows), Some(path)) = (
            self.pointed(event.position, file, None, window, cx),
            self.file_rows(file),
            self.files.get(file).map(|file| file.change.path.clone()),
        ) else {
            return;
        };
        let Some(drawn) = column_rows(rows, column) else {
            return;
        };
        let held = self
            .drawn_selection()
            .filter(|(held, _)| *held == file)
            .map(|(_, selection)| selection);
        let selection = TextSelection::for_menu(held, column, drawn, place);
        self.select(FileSelection { path, selection });
        self.text_menu = Some(event.position);
        cx.notify();
    }

    pub(crate) fn open_text_menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<AllChangesTab>,
    ) -> Option<AnyElement> {
        let menu_of: fn(&mut AllChangesTab) -> &mut Option<TextMenu> = |view| &mut view.text_menu;
        let can_copy = self.selected_text().is_some();
        let mut items = comment_items(self.lines_to_comment_on(), menu_of, cx);
        items.extend(text_menu_items(
            can_copy,
            AllChangesTab::copy_selection,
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

    pub(super) fn selected_text_to_find(&self) -> Option<String> {
        let (file, selection) = self.drawn_selection()?;
        text_to_find(
            column_rows(self.file_rows(file)?, selection.column)?,
            selection,
        )
    }

    fn extend_to_pointer(&mut self, window: &Window, cx: &App) {
        let (Some(position), Some((file, selection))) =
            (self.pointer.position, self.drawn_selection())
        else {
            return;
        };
        let column = selection.column;
        let Some((_, place)) = self.pointed(position, file, Some(column), window, cx) else {
            return;
        };
        let Some(drawn) = self
            .file_rows(file)
            .and_then(|rows| column_rows(rows, column))
        else {
            return;
        };
        let extended = selection.extended(drawn, place);
        if let Some(held) = self.selection.take() {
            self.select(FileSelection {
                selection: extended,
                ..held
            });
        }
    }

    /// Which way the drag scrolls its file's text sideways, and which way the list.
    fn autoscroll_directions(&self) -> (i32, i32) {
        let (Some(position), Some(held)) = (self.pointer.position, &self.selection) else {
            return (0, 0);
        };
        let bounds = self.list.viewport_bounds();
        let (left, width) = rows_across(bounds);
        let sideways = self.column_cache.get(&held.path).map_or(0, |measured| {
            let x = f32::from(position.x) - left;
            measured.autoscroll_side(held.selection.column, x, width)
        });
        let rows = side_past(
            f32::from(position.y),
            f32::from(bounds.top()),
            f32::from(bounds.bottom()),
        );
        (sideways, rows)
    }

    fn follow_autoscroll(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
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

    fn autoscroll_step(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let Some((file, _)) = self.drawn_selection().filter(|_| self.pointer.is_selecting) else {
            return;
        };
        let (sideways, rows) = self.autoscroll_directions();
        let step = row_height(file_font(cx).1);
        let (_, width) = rows_across(self.list.viewport_bounds());
        if !self.scroll_sideways_by(step * sideways as f32, file, width) && rows == 0 {
            return;
        }
        if rows != 0 {
            self.note_scrolled();
            self.list.scroll_by(px(step * rows as f32));
        }
        self.extend_to_pointer(window, cx);
        cx.notify();
    }

    fn selected_text(&self) -> Option<String> {
        let (file, selection) = self.drawn_selection().filter(|(_, it)| !it.is_empty())?;
        let rows = column_rows(self.file_rows(file)?, selection.column)?;
        Some(shown_text(rows, &shown_rows(&self.items, file), selection))
    }

    pub(crate) fn copy_selection(&mut self, cx: &mut Context<AllChangesTab>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// The whole of the file selected in, else of the file at the list's top.
    pub(crate) fn select_all(&mut self, cx: &mut Context<AllChangesTab>) {
        let top = self.items.get(self.list.logical_scroll_top().item_ix);
        let Some((file, column)) = self
            .drawn_selection()
            .map(|(file, selection)| (file, Some(selection.column)))
            .or_else(|| top.map(|item| (item.file(), None)))
        else {
            return;
        };
        let Some(column) = column.or_else(|| self.searched_column(file)) else {
            return;
        };
        let (Some(rows), Some(path)) = (
            self.file_rows(file).cloned(),
            self.files.get(file).map(|file| file.change.path.clone()),
        ) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, column) else {
            return;
        };
        let selection = TextSelection::all(column, drawn);
        self.select(FileSelection { path, selection });
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    /// Find's chosen match becomes the selection, so Copy takes what find
    /// chose, as the file tab's does.
    pub(super) fn select_found_match(&mut self) {
        let Some(found) = self.find.selected_match() else {
            return;
        };
        let Some(Item::Row { file, row }) = self.items.get(found.row) else {
            return;
        };
        let (Some(column), Some(path)) = (
            self.searched_column(*file),
            self.files.get(*file).map(|file| file.change.path.clone()),
        ) else {
            return;
        };
        let at = |offset| TextPoint { row: *row, offset };
        let range = at(found.range.start)..at(found.range.end);
        self.select(FileSelection {
            path,
            selection: TextSelection::of(column, range),
        });
    }

    /// After `path` is read again, the selection on the same rows, or none
    /// once they changed.
    pub(super) fn carry_selection(&mut self, path: &str, previous: Option<&FileRows>) {
        let Some(held) = self.selection.take_if(|held| held.path == path) else {
            return;
        };
        let column = held.selection.column;
        let after = self.file_of(path).and_then(|file| self.file_rows(file));
        let (Some(before), Some(after)) = (
            previous.and_then(|rows| column_rows(rows, column)),
            after.and_then(|rows| column_rows(rows, column)),
        ) else {
            return;
        };
        self.selection = held
            .selection
            .carried(before, after)
            .map(|selection| FileSelection {
                path: held.path,
                selection,
            });
    }

    /// A selection whose file is gone or no longer read lets go.
    pub(super) fn drop_unread_selection(&mut self) {
        let is_read = self
            .selection
            .as_ref()
            .and_then(|held| self.file_of(&held.path))
            .and_then(|file| self.file_rows(file))
            .is_some();
        if !is_read {
            self.selection = None;
            self.pointer = SelectionPointer::default();
        }
    }
}

impl DragSelecting for AllChangesTab {
    fn pointer(&self) -> &SelectionPointer {
        &self.pointer
    }

    fn is_dragging(&self) -> bool {
        self.pointer.is_selecting || self.is_dragging_gutter()
    }

    fn drag_rows(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A release the tab never heard, as when it was not drawn, ends the drag here.
        if event.pressed_button != Some(MouseButton::Left) {
            self.forget_gutter();
            self.end_selecting(cx);
            return;
        }
        if self.is_dragging_gutter() {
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
        if self.is_dragging_gutter() {
            self.release_gutter(window, cx);
        } else {
            self.end_selecting(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Vec<Item> {
        vec![
            Item::Header { file: 0 },
            Item::Row { file: 0, row: 0 },
            Item::Fold {
                file: 0,
                rows: 1..4,
            },
            Item::Row { file: 0, row: 4 },
            Item::Fold {
                file: 0,
                rows: 5..7,
            },
            Item::Bottom { file: 0 },
            Item::Header { file: 1 },
            Item::Row { file: 1, row: 0 },
            Item::Bottom { file: 1 },
        ]
    }

    #[test]
    fn a_pointer_past_the_file_it_began_in_is_held_to_that_files_rows() {
        let items = layout();

        assert_eq!(landing(&items, 0, 0), Some(Landing::Before(0)));
        assert_eq!(landing(&items, 3, 0), Some(Landing::Across(4)));
        assert_eq!(landing(&items, 2, 0), Some(Landing::Before(4)));
        assert_eq!(landing(&items, 4, 0), Some(Landing::After(4)));
        assert_eq!(landing(&items, 7, 0), Some(Landing::After(4)));
        assert_eq!(landing(&items, 1, 1), Some(Landing::Before(0)));
    }

    fn context_rows(texts: &[&str]) -> Vec<DiffRow> {
        let lines: Vec<multishell_daemon::DiffLine> = (1..)
            .zip(texts)
            .map(|(line, text)| {
                multishell_daemon::DiffLine::new(
                    multishell_daemon::LineKind::Context,
                    Some(line),
                    Some(line),
                    text,
                )
            })
            .collect();
        FileRows::build(&lines, false, false, &mut |_, _| Vec::new()).unified
    }

    #[test]
    fn copy_leaves_out_the_rows_a_fold_hides() {
        let rows = context_rows(&["zero", "one", "two", "three", "four"]);
        let shown = [0, 3, 4];
        let selection = TextSelection::of(
            SelectedColumn::Unified,
            TextPoint { row: 0, offset: 2 }..TextPoint { row: 4, offset: 2 },
        );

        assert_eq!(shown_text(&rows, &shown, &selection), "ro\nthree\nfo");
    }

    #[test]
    fn a_selection_ending_at_a_folded_rows_start_ends_at_the_next_row_shown() {
        let rows = context_rows(&["zero", "one", "two"]);
        let shown = [0, 2];
        let line = TextSelection::of(
            SelectedColumn::Unified,
            TextPoint { row: 0, offset: 0 }..TextPoint { row: 1, offset: 0 },
        );

        assert_eq!(shown_text(&rows, &shown, &line), "zero\n");
    }
}
