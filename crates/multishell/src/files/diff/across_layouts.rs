//! Where a row, a point, a match or a selection of one layout lies in the other, by source line,
//! as a row number names another line there.

use super::diff_rows::{DiffRow, FileRows, RowKind};
use super::rows_column::{RowsColumn, column_rows};
use super::scroll_place::{place_at_row, row_of_place};
use super::text_selection::{TextPoint, TextSelection, row_end};

/// The row the other layout shows `row`'s line on, as a file tab keeps its
/// top line; a split side's padding takes the next line.
pub(crate) fn row_across(rows: &FileRows, is_split: bool, row: usize) -> usize {
    let place = place_at_row(rows, is_split, row as f64, 0.0);
    row_of_place(rows, !is_split, &place).max(0.0) as usize
}

/// `point` on a Split side moved onto a row with a line: padding takes the
/// next line's start, else the end of the line before.
fn onto_line(side: &[DiffRow], column: RowsColumn, point: TextPoint) -> Option<TextPoint> {
    let has_line = |row: &usize| {
        side.get(*row)
            .and_then(|drawn| drawn.number_on(column.numbering()))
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
    column: RowsColumn,
    point: TextPoint,
) -> Option<(RowsColumn, TextPoint)> {
    let split = rows.split.as_ref()?;
    let (column, row, offset) = match column {
        RowsColumn::Unified => {
            let drawn = rows.unified.get(point.row)?;
            let (side, column) = match drawn.kind {
                RowKind::Removed => (&split.committed, RowsColumn::Committed),
                RowKind::Context | RowKind::Added | RowKind::Padding => {
                    (&split.on_disk, RowsColumn::OnDisk)
                }
            };
            let numbering = column.numbering();
            let line = drawn.number_on(numbering)?;
            let row = side
                .iter()
                .position(|row| row.number_on(numbering) == Some(line))?;
            (column, row, point.offset)
        }
        RowsColumn::Committed | RowsColumn::OnDisk => {
            let point = onto_line(column_rows(rows, column)?, column, point)?;
            let side = column_rows(rows, column)?;
            let line = side
                .get(point.row)
                .and_then(|drawn| drawn.number_on(column.numbering()))?;
            let is_line = |row: &DiffRow| row.number_on(column.numbering()) == Some(line);
            let row = rows.unified.iter().position(is_line)?;
            (RowsColumn::Unified, row, point.offset)
        }
    };
    let end = row_end(column_rows(rows, column)?, row);
    Some((
        column,
        TextPoint {
            row,
            offset: offset.min(end.offset),
        },
    ))
}

/// Where a match that find selected at `found` lies once the layout switches from `was_split`: find
/// searches the file on disk's side of a split, so a removed line gives way to the next line there.
pub(crate) fn found_across(
    rows: &FileRows,
    was_split: bool,
    found: TextPoint,
) -> Option<TextPoint> {
    let (column, on_disk) = if was_split {
        (RowsColumn::OnDisk, found)
    } else {
        let column = RowsColumn::Unified;
        (column, onto_line(&rows.unified, column, found)?)
    };
    point_across(rows, column, on_disk).map(|(_, moved)| moved)
}

/// `selection` on the same lines in the other layout, in the column its start lands in; an end on
/// Split's other side ends at its row's end, never above the start's row.
pub(crate) fn selection_across(
    rows: &FileRows,
    selection: &TextSelection,
) -> Option<TextSelection> {
    let range = &selection.range;
    let (column, start) = point_across(rows, selection.column, range.start)?;
    let (end_column, end) = point_across(rows, selection.column, range.end)?;
    let end = if end_column == column {
        end
    } else {
        row_end(column_rows(rows, column)?, end.row.max(start.row))
    };
    Some(TextSelection::of(column, start..end.max(start)))
}

#[cfg(test)]
mod tests {
    use super::super::diff_rows::tests::patched_rows;
    use super::*;

    fn replaced() -> FileRows {
        patched_rows(&[" keep", "-old two", "-old three", "+new two", " tail"])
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
            point_across(&rows, RowsColumn::Unified, at(2, 4)),
            Some((RowsColumn::Committed, at(2, 4)))
        );
        assert_eq!(
            point_across(&rows, RowsColumn::Unified, at(3, 4)),
            Some((RowsColumn::OnDisk, at(1, 4)))
        );
        assert_eq!(
            point_across(&rows, RowsColumn::OnDisk, at(1, 4)),
            Some((RowsColumn::Unified, at(3, 4)))
        );
    }

    #[test]
    fn a_point_on_splits_padding_moves_to_the_next_line_in_unified() {
        let rows = replaced();

        assert_eq!(
            point_across(&rows, RowsColumn::OnDisk, at(2, 0)),
            Some((RowsColumn::Unified, at(4, 0)))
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
        let in_unified = TextSelection::of(RowsColumn::Unified, at(3, 0)..at(4, 2));

        let in_split = selection_across(&rows, &in_unified);
        let back = in_split
            .as_ref()
            .and_then(|selection| selection_across(&rows, selection));

        assert_eq!(
            in_split,
            Some(TextSelection::of(RowsColumn::OnDisk, at(1, 0)..at(3, 2)))
        );
        assert_eq!(back, Some(in_unified));
    }

    #[test]
    fn a_selection_from_a_removed_line_into_an_added_one_ends_on_the_left_side() {
        let rows = replaced();
        let across_sides = TextSelection::of(RowsColumn::Unified, at(2, 4)..at(3, 3));

        assert_eq!(
            selection_across(&rows, &across_sides),
            Some(TextSelection::of(RowsColumn::Committed, at(2, 4)..at(2, 9)))
        );
    }
}
