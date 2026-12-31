//! Selection and Copy in the All changes tab: a selection lies in one file's column, and Copy takes
//! only the rows shown. text_selection decides; see docs/design/files/all-changes-tab.md.

use gpui::{App, Context, MouseDownEvent, Pixels, Point, Window, px};
use multishell_ui::autoscroll::side_past;

use super::super::diff::diff_rows::{DiffRow, FileRows};
use super::super::diff::rows_column::{RowsColumn, column_rows, text_x};
use super::super::diff::text_selection::{TextPoint, TextSelection, copied_text, row_end};
use super::super::drag_selecting::{DragSelecting, SelectionPointer, offset_at_x};
use super::super::text_menu::TextMenu;
use super::super::{file_font, file_row_height};
use super::item_geometry::{file_items, rows_across, shown_rows};
use super::{AllChangesTab, Item};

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

/// The text a press fell on, `drawn` being the rows of its column.
struct PressedText<'a> {
    file: usize,
    path: String,
    column: RowsColumn,
    place: TextPoint,
    drawn: &'a [DiffRow],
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
        Some(Item::TopGap | Item::Header { .. }) => Landing::Before(first),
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
        None => row_end(drawn, drawn.len().saturating_sub(1)),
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
    /// The user's, or find's: one off the stepped change lets go of its box,
    /// as the next step counts from here.
    pub(super) fn select(&mut self, held: FileSelection) {
        let row = held.selection.range.start.row;
        let is_in_the_box = self.stepped_box().is_some_and(|(file, rows)| {
            rows.contains(&row) && self.file_of(&held.path) == Some(file)
        });
        if !is_in_the_box {
            self.stepped = None;
            self.unread_change = None;
        }
        self.selection = Some(held);
    }

    /// The selection the layout draws, and its file: one made in Split is let
    /// go in Unified.
    pub(super) fn shown_selection(&self) -> Option<(usize, &TextSelection)> {
        let held = self.selection.as_ref()?;
        let file = self.file_of(&held.path)?;
        let is_split = self.searched_column(file)?.is_split();
        (held.selection.column.is_split() == is_split).then_some((file, &held.selection))
    }

    fn shown_selection_in(&self, file: usize) -> Option<&TextSelection> {
        self.shown_selection()
            .filter(|(held, _)| *held == file)
            .map(|(_, selection)| selection)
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
        column: Option<RowsColumn>,
        window: &Window,
        cx: &App,
    ) -> Option<(RowsColumn, TextPoint)> {
        let rows = self.file_rows(file)?;
        let measured = self.column_cache.get(self.path_of(file)?)?;
        let is_split = self.searched_column(file)?.is_split();
        let (left, width) = rows_across(self.list.viewport_bounds());
        let x = f32::from(position.x) - left;
        let column = column.unwrap_or_else(|| RowsColumn::under(x, width, is_split));
        let drawn = column_rows(rows, column)?;
        let place = match landing(&self.items, self.item_at(position.y), file)? {
            Landing::Before(row) => TextPoint { row, offset: 0 },
            Landing::After(row) => row_end(drawn, row),
            Landing::Across(row) => {
                let text = drawn.get(row).map_or("", |line| line.text.as_ref());
                let gutter = measured.gutter_width(column.index())?;
                let offset_x = self.offset_x(file, width);
                let on_text = text_x(x, column, width, gutter, offset_x);
                let (font, size) = file_font(cx);
                TextPoint {
                    row,
                    offset: offset_at_x(window, &font, size, text, on_text).min(text.len()),
                }
            }
        };
        Some((column, place))
    }

    /// `None` where item `item` is no row, or its file's columns are not measured yet.
    fn pressed_text(
        &self,
        item: usize,
        position: Point<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Option<PressedText<'_>> {
        let Item::Row { file, .. } = self.items.get(item)? else {
            return None;
        };
        let file = *file;
        let (column, place) = self.pointed(position, file, None, window, cx)?;
        Some(PressedText {
            file,
            path: self.path_of(file)?.to_owned(),
            column,
            place,
            drawn: column_rows(self.file_rows(file)?, column)?,
        })
    }

    /// One click places, two take a word, three a line; Shift grows the
    /// selection in the same file and column instead.
    pub(super) fn press_row(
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
        let Some(pressed) = self.pressed_text(item, event.position, window, cx) else {
            return;
        };
        let PressedText {
            file,
            path,
            column,
            place,
            drawn,
        } = pressed;
        let selection =
            TextSelection::for_press(self.shown_selection_in(file), column, drawn, place, event);
        self.select(FileSelection { path, selection });
        self.pointer.is_selecting = true;
        self.pointer.position = Some(event.position);
        cx.notify();
    }

    /// A right click on item `item`, which opens the text's menu on what it
    /// fell on.
    pub(super) fn press_for_menu(
        &mut self,
        item: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(pressed) = self.pressed_text(item, event.position, window, cx) else {
            return;
        };
        let PressedText {
            file,
            path,
            column,
            place,
            drawn,
        } = pressed;
        let held = self.shown_selection_in(file);
        let selection = TextSelection::for_menu(held, column, drawn, place);
        self.select(FileSelection { path, selection });
        self.text_menu = Some(event.position);
        cx.notify();
    }

    /// The whole of the file selected in, else of the file at the list's top.
    pub(super) fn select_all(&mut self, cx: &mut Context<AllChangesTab>) {
        let top = self.items.get(self.list.logical_scroll_top().item_ix);
        let Some((file, column)) = self
            .shown_selection()
            .map(|(file, selection)| (file, Some(selection.column)))
            .or_else(|| top.map(|item| (item.file(), None)))
        else {
            return;
        };
        let Some(column) = column.or_else(|| self.searched_column(file)) else {
            return;
        };
        let Some((rows, path)) = self.rows_and_path_of(file) else {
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
        let Some(Item::Row { file, row }) = self.items.get(found.at.0) else {
            return;
        };
        let (Some(column), Some(path)) = (
            self.searched_column(*file),
            self.path_of(*file).map(str::to_owned),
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

    fn pointer_mut(&mut self) -> &mut SelectionPointer {
        &mut self.pointer
    }

    fn selected_text(&self, _: &App) -> Option<String> {
        let (file, selection) = self.shown_selection().filter(|(_, it)| !it.is_empty())?;
        let rows = column_rows(self.file_rows(file)?, selection.column)?;
        Some(shown_text(rows, &shown_rows(&self.items, file), selection))
    }

    fn extend_to_pointer(&mut self, window: &Window, cx: &App) {
        let (Some(position), Some((file, selection))) =
            (self.pointer.position, self.shown_selection())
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

    fn autoscroll_step(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let Some((file, _)) = self.shown_selection().filter(|_| self.pointer.is_selecting) else {
            return;
        };
        let (sideways, rows) = self.autoscroll_directions();
        let step = file_row_height(cx);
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

    fn opened_text_menu(&self) -> Option<TextMenu> {
        self.text_menu
    }

    fn text_menu_slot(&mut self) -> &mut Option<TextMenu> {
        &mut self.text_menu
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::diff::diff_rows::tests::patched_rows;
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

    #[test]
    fn copy_leaves_out_the_rows_a_fold_hides() {
        let rows = patched_rows(&[" zero", " one", " two", " three", " four"]).unified;
        let shown = [0, 3, 4];
        let selection = TextSelection::of(
            RowsColumn::Unified,
            TextPoint { row: 0, offset: 2 }..TextPoint { row: 4, offset: 2 },
        );

        assert_eq!(shown_text(&rows, &shown, &selection), "ro\nthree\nfo");
    }

    #[test]
    fn a_selection_ending_at_a_folded_rows_start_ends_at_the_next_row_shown() {
        let rows = patched_rows(&[" zero", " one", " two"]).unified;
        let shown = [0, 2];
        let line = TextSelection::of(
            RowsColumn::Unified,
            TextPoint { row: 0, offset: 0 }..TextPoint { row: 1, offset: 0 },
        );

        assert_eq!(shown_text(&rows, &shown, &line), "zero\n");
    }
}
