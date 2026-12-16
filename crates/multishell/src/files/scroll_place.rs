//! A file tab's scroll held by its top line, not its row, which Unified, Split
//! and the font size each move; see Docs/design/files/file-tabs.md.

use std::ops::Range;

use multishell_core::model::tabs::FileTabScroll;

use super::diff_rows::{DiffRow, FileRows, RowKind};

/// The place with `row` at the top. Split takes its left side's line where
/// that is removed, which Unified lists first, so a switch back lands there.
pub(crate) fn place_at_row(rows: &FileRows, is_split: bool, row: f64, x: f64) -> FileTabScroll {
    match (&rows.split, is_split) {
        (Some(split), true) => {
            let top = row.floor().max(0.0) as usize;
            let shows_removed = split
                .committed
                .get(top)
                .is_some_and(|it| it.kind == RowKind::Removed);
            let side = if shows_removed {
                &split.committed
            } else {
                &split.on_disk
            };
            side_place(side, row, x)
        }
        _ => side_place(&rows.unified, row, x),
    }
}

/// The row a place puts at the top in the layout shown, a fraction where it
/// was cut, never past the last row.
pub(crate) fn row_of_place(rows: &FileRows, is_split: bool, place: &FileTabScroll) -> f64 {
    match (&rows.split, is_split) {
        (Some(split), true) if place.is_committed_line => side_row(&split.committed, place),
        (Some(split), true) => side_row(&split.on_disk, place),
        _ => side_row(&rows.unified, place),
    }
}

/// The row at the top of a list scrolled `offset_y` down, a negative offset.
pub(crate) fn top_row(offset_y: f32, row_height: f32) -> f64 {
    if row_height <= 0.0 {
        return 0.0;
    }
    f64::from((-offset_y).max(0.0) / row_height)
}

/// The rows a view `height` tall shows of a list scrolled `offset_y` down,
/// those partly in view included.
pub(crate) fn rows_in_view(offset_y: f32, height: f32, row_height: f32) -> Range<usize> {
    let first = top_row(offset_y, row_height).floor() as usize;
    let end = top_row(offset_y - height, row_height).ceil() as usize;
    first..end
}

/// The list's offset that puts `row` at the top.
pub(crate) fn offset_for_row(row: f64, row_height: f32) -> f32 {
    -(row as f32 * row_height)
}

/// The top row's line on disk, else the next row's with one, else the one
/// before; the committed line where the top row has only that.
fn side_place(rows: &[DiffRow], row: f64, x: f64) -> FileTabScroll {
    let last = rows.len().saturating_sub(1);
    let top = (row.floor().max(0.0) as usize).min(last);
    let place = |line: u32, is_committed_line, anchor: usize| FileTabScroll {
        line: i64::from(line),
        is_committed_line,
        rows_from_line: row - anchor as f64,
        x,
    };
    if let Some(drawn) = rows.get(top)
        && drawn.new_number.is_none()
        && let Some(line) = drawn.old_number
    {
        return place(line, true, top);
    }
    let after = (top..rows.len()).find(|index| rows.get(*index).is_some_and(on_disk));
    let before = || {
        (0..top)
            .rev()
            .find(|index| rows.get(*index).is_some_and(on_disk))
    };
    let anchor = after.or_else(before);
    match anchor.and_then(|index| Some((index, rows.get(index)?.new_number?))) {
        Some((index, line)) => place(line, false, index),
        None => FileTabScroll {
            line: 0,
            is_committed_line: false,
            rows_from_line: row,
            x,
        },
    }
}

fn on_disk(row: &DiffRow) -> bool {
    row.new_number.is_some()
}

/// The first row with the place's line or a later one, by the committed
/// numbering where the file's has none.
fn side_row(rows: &[DiffRow], place: &FileTabScroll) -> f64 {
    let last = rows.len().saturating_sub(1) as f64;
    if place.line <= 0 {
        return place.rows_from_line.max(0.0).min(last);
    }
    let reaches = |number: Option<u32>| number.map_or(0, i64::from) >= place.line;
    let by_disk = || rows.iter().position(|row| reaches(row.new_number));
    let by_committed = || rows.iter().position(|row| reaches(row.old_number));
    let anchor = if place.is_committed_line {
        by_committed()
    } else {
        by_disk().or_else(by_committed)
    };
    let anchor = anchor.map_or(last, |index| index as f64);
    (anchor + place.rows_from_line).max(0.0).min(last)
}

#[cfg(test)]
mod tests;
