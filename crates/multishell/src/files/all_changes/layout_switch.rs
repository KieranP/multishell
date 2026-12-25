//! A switch between Unified and Split keeps the top line, the selection and find's match by source
//! line, as a row number names another line in the other.

use std::sync::Arc;

use gpui::{Context, px};

use super::super::diff::diff_rows::{DiffRow, FileRows, RowKind};
use super::super::diff::scroll_place::{place_at_row, row_of_place};
use super::super::diff::text_selection::{SelectedColumn, TextPoint, TextSelection, column_rows};
use super::super::drag_selecting::GutterDragging;
use super::selection::FileSelection;
use super::{AllChangesTab, ItemKey};

/// The row the other layout shows `row`'s line on, as a file tab keeps its
/// top line; a split side's padding takes the next line.
fn row_across(rows: &FileRows, is_split: bool, row: usize) -> usize {
    let place = place_at_row(rows, is_split, row as f64, 0.0);
    row_of_place(rows, !is_split, &place).max(0.0) as usize
}

/// A row's line in the file `column` shows: committed on Split's left side.
fn line_in(column: SelectedColumn, row: &DiffRow) -> Option<u32> {
    match column {
        SelectedColumn::Committed => row.old_number,
        SelectedColumn::Unified | SelectedColumn::OnDisk => row.new_number,
    }
}

/// `point` on a Split side moved onto a row with a line: padding takes the
/// next line's start, else the end of the line before.
fn onto_line(side: &[DiffRow], column: SelectedColumn, point: TextPoint) -> Option<TextPoint> {
    let has_line = |row: &usize| {
        side.get(*row)
            .and_then(|drawn| line_in(column, drawn))
            .is_some()
    };
    if has_line(&point.row) {
        return Some(point);
    }
    let next = (point.row..side.len()).find(has_line);
    let before = || (0..point.row).rev().find(has_line);
    match next {
        Some(row) => Some(TextPoint { row, offset: 0 }),
        None => before().map(|row| TextPoint {
            row,
            offset: usize::MAX,
        }),
    }
}

/// `point` in `column` moved to the other layout, onto its line in the column
/// that shows it there: Split's left side for a removed line.
fn point_across(
    rows: &FileRows,
    column: SelectedColumn,
    point: TextPoint,
) -> Option<(SelectedColumn, TextPoint)> {
    let split = rows.split.as_ref()?;
    let (column, row, offset) = match column {
        SelectedColumn::Unified => {
            let drawn = rows.unified.get(point.row)?;
            let (side, column) = match drawn.kind {
                RowKind::Removed => (&split.committed, SelectedColumn::Committed),
                RowKind::Context | RowKind::Added | RowKind::Padding => {
                    (&split.on_disk, SelectedColumn::OnDisk)
                }
            };
            let line = line_in(column, drawn)?;
            let row = side
                .iter()
                .position(|row| line_in(column, row) == Some(line))?;
            (column, row, point.offset)
        }
        SelectedColumn::Committed | SelectedColumn::OnDisk => {
            let point = onto_line(column_rows(rows, column)?, column, point)?;
            let side = column_rows(rows, column)?;
            let line = side
                .get(point.row)
                .and_then(|drawn| line_in(column, drawn))?;
            let is_line = |row: &DiffRow| match column {
                SelectedColumn::Committed => row.old_number == Some(line),
                SelectedColumn::Unified | SelectedColumn::OnDisk => row.new_number == Some(line),
            };
            let row = rows.unified.iter().position(is_line)?;
            (SelectedColumn::Unified, row, point.offset)
        }
    };
    let length = column_rows(rows, column)?
        .get(row)
        .map_or(0, |drawn| drawn.text.len());
    Some((
        column,
        TextPoint {
            row,
            offset: offset.min(length),
        },
    ))
}

/// Where a match that find selected at `found` lies once the layout switches from `was_split`: find
/// searches the file on disk's side of a split, so a removed line gives way to the next line there.
pub(in crate::files) fn found_across(
    rows: &FileRows,
    was_split: bool,
    found: TextPoint,
) -> Option<TextPoint> {
    let (column, on_disk) = if was_split {
        (SelectedColumn::OnDisk, found)
    } else {
        let column = SelectedColumn::Unified;
        (column, onto_line(&rows.unified, column, found)?)
    };
    point_across(rows, column, on_disk).map(|(_, moved)| moved)
}

/// `selection` on the same lines in the other layout, in the column its start lands in; an end on
/// Split's other side ends at its row's end, never above the start's row.
fn selection_across(rows: &FileRows, selection: &TextSelection) -> Option<TextSelection> {
    let range = &selection.range;
    let (column, start) = point_across(rows, selection.column, range.start)?;
    let (end_column, end) = point_across(rows, selection.column, range.end)?;
    let end = if end_column == column {
        end
    } else {
        let row = end.row.max(start.row);
        let length = column_rows(rows, column)?
            .get(row)
            .map_or(0, |drawn| drawn.text.len());
        TextPoint {
            row,
            offset: length,
        }
    };
    Some(TextSelection::of(column, start..end.max(start)))
}

impl AllChangesTab {
    /// `path`'s rows where a switch of layout moves them: a full-width file
    /// is drawn alike in both.
    fn switched_rows(&self, path: &str) -> Option<Arc<FileRows>> {
        let rows = self.file_rows(self.file_of(path)?)?;
        rows.offers_split().then(|| rows.clone())
    }

    pub(super) fn switch_layout(&mut self, shows_split: bool, cx: &mut Context<AllChangesTab>) {
        let was_split = self.shows_split;
        if shows_split == was_split {
            return;
        }
        let mut held = self.held_places();
        held.stepped = None;
        if let Some((path, key, offset)) = held.top.take() {
            let rows = self.switched_rows(&path);
            held.top = Some(match (rows, key) {
                (Some(rows), ItemKey::Row(row)) => (
                    path,
                    ItemKey::Row(row_across(&rows, was_split, row)),
                    offset,
                ),
                (Some(rows), ItemKey::Fold(start) | ItemKey::Cards(start)) => (
                    path,
                    ItemKey::Row(row_across(&rows, was_split, start)),
                    px(0.0),
                ),
                (_, key) => (path, key, offset),
            });
        }
        held.found = held
            .found
            .map(|found| match self.switched_rows(&found.path) {
                Some(rows) => found.across(&rows, was_split),
                None => found,
            });
        if let Some(held) = self.selection.take() {
            let rows = self.switched_rows(&held.path);
            self.selection = match rows {
                Some(rows) if held.selection.column.is_split() == was_split => {
                    selection_across(&rows, &held.selection).map(|selection| FileSelection {
                        path: held.path,
                        selection,
                    })
                }
                _ => Some(held),
            };
        }
        self.shows_split = shows_split;
        self.forget_gutter();
        self.lay_out(held, cx);
        if shows_split {
            self.read_for_split(cx);
        }
    }

    /// Rows read for Unified lack some of the colours of Split's left column.
    fn read_for_split(&mut self, cx: &mut Context<AllChangesTab>) {
        for (index, file) in self.files.iter().enumerate() {
            let path = &file.change.path;
            let offers_split = self
                .file_rows(index)
                .is_some_and(|rows| rows.offers_split());
            if offers_split || self.reads.contains_key(path) {
                self.read_queue.push(path);
            }
        }
        self.pump_reads(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::covered_window_tests::last_line_is_commented;
    use super::super::covered_window_tests::opened_in_all_changes;
    use super::*;
    use multishell_daemon::{DiffLine, LineKind};

    /// Line 1 kept, lines 2 and 3 replaced by one line, line 4 kept.
    fn replaced() -> FileRows {
        let lines = [
            DiffLine::new(LineKind::Context, Some(1), Some(1), "keep"),
            DiffLine::new(LineKind::Removed, Some(2), None, "old two"),
            DiffLine::new(LineKind::Removed, Some(3), None, "old three"),
            DiffLine::new(LineKind::Added, None, Some(2), "new two"),
            DiffLine::new(LineKind::Context, Some(4), Some(3), "tail"),
        ];
        FileRows::build(&lines, false, false)
    }

    fn at(row: usize, offset: usize) -> TextPoint {
        TextPoint { row, offset }
    }

    #[test]
    fn a_rows_line_is_on_another_row_in_the_other_layout_and_back() {
        let rows = replaced();

        assert_eq!(row_across(&rows, false, 3), 1);
        assert_eq!(row_across(&rows, false, 4), 3);
        assert_eq!(row_across(&rows, true, 3), 4);
        assert_eq!(row_across(&rows, true, 1), 1);
    }

    #[test]
    fn a_removed_line_moves_to_splits_left_side_and_an_added_one_to_its_right() {
        let rows = replaced();

        assert_eq!(
            point_across(&rows, SelectedColumn::Unified, at(2, 4)),
            Some((SelectedColumn::Committed, at(2, 4)))
        );
        assert_eq!(
            point_across(&rows, SelectedColumn::Unified, at(3, 4)),
            Some((SelectedColumn::OnDisk, at(1, 4)))
        );
        assert_eq!(
            point_across(&rows, SelectedColumn::OnDisk, at(1, 4)),
            Some((SelectedColumn::Unified, at(3, 4)))
        );
    }

    #[test]
    fn a_point_on_splits_padding_moves_to_the_next_line_in_unified() {
        let rows = replaced();

        assert_eq!(
            point_across(&rows, SelectedColumn::OnDisk, at(2, 0)),
            Some((SelectedColumn::Unified, at(4, 0)))
        );
    }

    #[test]
    fn a_match_on_a_removed_line_moves_to_the_next_line_on_splits_right_side() {
        let rows = replaced();

        assert_eq!(found_across(&rows, false, at(2, 4)), Some(at(1, 0)));
        assert_eq!(found_across(&rows, false, at(3, 4)), Some(at(1, 4)));
        assert_eq!(found_across(&rows, true, at(3, 2)), Some(at(4, 2)));
    }

    #[test]
    fn a_selection_keeps_its_lines_across_a_switch_and_back() {
        let rows = replaced();
        let in_unified = TextSelection::of(SelectedColumn::Unified, at(3, 0)..at(4, 2));

        let in_split = selection_across(&rows, &in_unified);
        let back = in_split
            .as_ref()
            .and_then(|selection| selection_across(&rows, selection));

        assert_eq!(
            in_split,
            Some(TextSelection::of(
                SelectedColumn::OnDisk,
                at(1, 0)..at(3, 2)
            ))
        );
        assert_eq!(back, Some(in_unified));
    }

    #[test]
    fn a_selection_from_a_removed_line_into_an_added_one_ends_on_the_left_side() {
        let rows = replaced();
        let across_sides = TextSelection::of(SelectedColumn::Unified, at(2, 4)..at(3, 3));

        assert_eq!(
            selection_across(&rows, &across_sides),
            Some(TextSelection::of(
                SelectedColumn::Committed,
                at(2, 4)..at(2, 9)
            ))
        );
    }

    #[test]
    fn choosing_split_colours_its_left_column_from_the_committed_text() {
        let (mut opened, view) = opened_in_all_changes();
        opened.uncomment_last_line(&view);
        let commented = opened
            .scratch
            .cx
            .read(|cx| last_line_is_commented(&view, cx));
        assert_eq!(commented, Some([false, false]));

        opened.choose_split();

        opened.scratch.until(|cx| {
            let commented = cx.read(|cx| last_line_is_commented(&view, cx));
            commented == Some([true, false])
        });
    }
}
