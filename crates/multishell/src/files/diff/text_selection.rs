//! A file tab's selection, decided over plain rows: where a pointer lands, how a drag grows it,
//! where a re-read carries it and what Copy takes.

use std::ops::{Range, RangeInclusive};

use multishell_core::model::review_comment::DiffSide;
use multishell_core::shared::cycle_direction::CycleDirection;
use unicode_segmentation::UnicodeSegmentation;

use super::diff_rows::{DiffRow, FileRows, RowKind};

/// A place between characters: a row, and a byte offset into its drawn text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TextPoint {
    pub(crate) row: usize,
    pub(crate) offset: usize,
}

/// The column a selection lies in. A split keeps it to one side, and a switch
/// between Unified and Split lets it go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectedColumn {
    Unified,
    Committed,
    OnDisk,
}

impl SelectedColumn {
    /// The column drawn `index` from the left.
    pub(crate) fn at(index: usize, is_split: bool) -> SelectedColumn {
        match (is_split, index) {
            (false, _) => SelectedColumn::Unified,
            (true, 0) => SelectedColumn::Committed,
            (true, _) => SelectedColumn::OnDisk,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            SelectedColumn::Unified | SelectedColumn::Committed => 0,
            SelectedColumn::OnDisk => 1,
        }
    }

    pub(crate) fn is_split(self) -> bool {
        self != SelectedColumn::Unified
    }

    /// The side a split's column shows; Unified shows both.
    pub(crate) fn side(self) -> Option<DiffSide> {
        match self {
            SelectedColumn::Unified => None,
            SelectedColumn::Committed => Some(DiffSide::Committed),
            SelectedColumn::OnDisk => Some(DiffSide::OnDisk),
        }
    }
}

/// A column's rows, `None` where the read has no split.
pub(crate) fn column_rows(rows: &FileRows, column: SelectedColumn) -> Option<&[DiffRow]> {
    match column {
        SelectedColumn::Unified => Some(&rows.unified),
        SelectedColumn::Committed => rows.split.as_ref().map(|split| split.committed.as_slice()),
        SelectedColumn::OnDisk => rows.split.as_ref().map(|split| split.on_disk.as_slice()),
    }
}

/// Whose numbers the column's gutter shows.
pub(crate) fn numbering(column: SelectedColumn) -> DiffSide {
    column.side().unwrap_or(DiffSide::OnDisk)
}

/// What one, two or three clicks chose, and what a drag from them grows by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Character,
    Word,
    Line,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextSelection {
    pub(crate) column: SelectedColumn,
    /// What the click chose, which every drag and Shift-click keeps.
    anchor: Range<TextPoint>,
    unit: Unit,
    pub(crate) range: Range<TextPoint>,
}

impl TextSelection {
    /// One click places the selection, two choose a word and three a line.
    pub(crate) fn press(
        column: SelectedColumn,
        rows: &[DiffRow],
        point: TextPoint,
        click_count: usize,
    ) -> TextSelection {
        let unit = match click_count {
            0 | 1 => Unit::Character,
            2 => Unit::Word,
            _ => Unit::Line,
        };
        let anchor = unit_around(rows, point, unit);
        TextSelection {
            column,
            range: anchor.clone(),
            anchor,
            unit,
        }
    }

    /// Exactly `range`, as a find's match is selected.
    pub(crate) fn of(column: SelectedColumn, range: Range<TextPoint>) -> TextSelection {
        TextSelection {
            column,
            anchor: range.clone(),
            unit: Unit::Character,
            range,
        }
    }

    pub(crate) fn all(column: SelectedColumn, rows: &[DiffRow]) -> TextSelection {
        let end = rows
            .len()
            .checked_sub(1)
            .map_or_else(TextPoint::default, |row| row_end(rows, row));
        TextSelection::of(column, TextPoint::default()..end)
    }

    /// Grown from what the click chose to take in `point`, by the click's unit.
    pub(crate) fn extended(&self, rows: &[DiffRow], point: TextPoint) -> TextSelection {
        let reached = unit_around(rows, point, self.unit);
        TextSelection {
            range: self.anchor.start.min(reached.start)..self.anchor.end.max(reached.end),
            ..self.clone()
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.range.is_empty()
    }

    /// The rows it reaches into, a caret's one row among them.
    pub(crate) fn touched_rows(&self, row_count: usize) -> Option<RangeInclusive<usize>> {
        touched_rows(&self.range, row_count)
    }

    /// The row a change step counts from; `None` for a caret at the very top,
    /// which has not gone past a change on the first row.
    pub(crate) fn row_to_step_from(&self) -> Option<usize> {
        let is_at_top = self.range == (TextPoint::default()..TextPoint::default());
        (!is_at_top).then_some(self.range.start.row)
    }

    /// The end a Shift and arrow moves: the one the last drag or key reached.
    pub(crate) fn caret(&self) -> TextPoint {
        if self.is_before_its_anchor() {
            self.range.start
        } else {
            self.range.end
        }
    }

    /// The other end held and the caret moved, by the character from here on.
    pub(crate) fn with_caret(&self, caret: TextPoint) -> TextSelection {
        let held = if self.is_before_its_anchor() {
            self.range.end
        } else {
            self.range.start
        };
        TextSelection {
            column: self.column,
            anchor: held..held,
            unit: Unit::Character,
            range: held.min(caret)..held.max(caret),
        }
    }

    /// The same text, its caret the end `direction` leads to.
    pub(crate) fn turned(&self, direction: CycleDirection) -> TextSelection {
        let held = match direction {
            CycleDirection::Previous => self.range.end,
            CycleDirection::Next => self.range.start,
        };
        TextSelection {
            anchor: held..held,
            unit: Unit::Character,
            ..self.clone()
        }
    }

    fn is_before_its_anchor(&self) -> bool {
        self.range.start < self.anchor.start
    }

    /// What a right click at `point` acts on: the selection it fell in, else
    /// the word there, as a Mac text view takes.
    pub(crate) fn for_menu(
        shown: Option<&TextSelection>,
        column: SelectedColumn,
        rows: &[DiffRow],
        point: TextPoint,
    ) -> TextSelection {
        shown
            .filter(|it| it.column == column && it.range.contains(&point))
            .cloned()
            .unwrap_or_else(|| TextSelection::press(column, rows, point, 2))
    }

    /// Where the selection lands after a re-read: on the same run of rows, the
    /// copy nearest where they were, or nowhere once one of them has gone.
    pub(crate) fn carried(&self, previous: &[DiffRow], rows: &[DiffRow]) -> Option<TextSelection> {
        let touched = self.touched_rows(previous.len())?;
        let first = *touched.start();
        let selected = previous.get(touched)?;
        let is_same = |start: usize| {
            rows.get(start..start + selected.len())
                .is_some_and(|candidate| {
                    candidate
                        .iter()
                        .zip(selected)
                        .all(|(row, was)| row.kind == was.kind && row.text == was.text)
                })
        };
        let last_start = rows.len().checked_sub(selected.len())?;
        let start = nearest_first(first, last_start).find(|start| is_same(*start))?;
        let moved = |point: TextPoint| {
            let row = (point.row + start).saturating_sub(first);
            match rows.get(row) {
                Some(drawn) => TextPoint {
                    row,
                    offset: point.offset.min(drawn.text.len()),
                },
                None => row_end(rows, rows.len().saturating_sub(1)),
            }
        };
        Some(TextSelection {
            column: self.column,
            anchor: moved(self.anchor.start)..moved(self.anchor.end),
            unit: self.unit,
            range: moved(self.range.start)..moved(self.range.end),
        })
    }
}

/// Starts from `first` outward, nearer before further, up to `last`.
fn nearest_first(first: usize, last: usize) -> impl Iterator<Item = usize> {
    let reach = first.max(last);
    (0..=reach)
        .flat_map(move |distance| {
            let below = first.checked_sub(distance);
            let above = (distance > 0).then(|| first + distance);
            [below, above]
        })
        .flatten()
        .filter(move |start| *start <= last)
}

/// The rows a selection reaches into, one ending at a row's start not
/// reaching it; `None` for no rows.
fn touched_rows(range: &Range<TextPoint>, row_count: usize) -> Option<RangeInclusive<usize>> {
    let last_row = row_count.checked_sub(1)?;
    let end = if range.end.row > range.start.row && range.end.offset == 0 {
        range.end.row - 1
    } else {
        range.end.row
    };
    Some(range.start.row.min(last_row)..=end.min(last_row))
}

fn row_end(rows: &[DiffRow], row: usize) -> TextPoint {
    TextPoint {
        row,
        offset: rows.get(row).map_or(0, |drawn| drawn.text.len()),
    }
}

fn unit_around(rows: &[DiffRow], point: TextPoint, unit: Unit) -> Range<TextPoint> {
    let at = |offset| TextPoint {
        row: point.row,
        offset,
    };
    match unit {
        Unit::Character => point..point,
        Unit::Word => {
            let text = rows.get(point.row).map_or("", |row| row.text.as_ref());
            let word = word_around(text, point.offset);
            at(word.start)..at(word.end)
        }
        Unit::Line if point.row + 1 < rows.len() => {
            at(0)..TextPoint {
                row: point.row + 1,
                offset: 0,
            }
        }
        Unit::Line => at(0)..row_end(rows, point.row),
    }
}

/// The word, run of spaces or mark a double-click at `offset` chooses; at the
/// end of the line, the last one.
fn word_around(text: &str, offset: usize) -> Range<usize> {
    let segments = text
        .split_word_bound_indices()
        .map(|(start, segment)| start..start + segment.len());
    let mut last = None;
    for segment in segments {
        if offset < segment.end {
            return segment;
        }
        last = Some(segment);
    }
    last.unwrap_or(offset..offset)
}

/// The stretch of one row a selection holds, and whether it runs on past the
/// row's end, so its tint reaches the edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowSelection {
    pub(crate) range: Range<usize>,
    pub(crate) runs_past_end: bool,
}

pub(crate) fn selected_on_row(
    selected: &Range<TextPoint>,
    row: usize,
    length: usize,
) -> Option<RowSelection> {
    let (start, end) = (selected.start, selected.end);
    if row < start.row || row > end.row {
        return None;
    }
    let from = if row == start.row { start.offset } else { 0 };
    let to = if row == end.row { end.offset } else { length };
    let runs_past_end = row < end.row;
    (from < to || runs_past_end).then(|| RowSelection {
        range: from.min(length)..to.min(length),
        runs_past_end,
    })
}

/// What Cmd+F finds of a selection: its text as the file holds it, which find
/// searches, less trailing blanks; `None` for a blank one or one over several rows.
pub(crate) fn text_to_find(rows: &[DiffRow], selection: &TextSelection) -> Option<String> {
    let touched = touched_rows(&selection.range, rows.len())?;
    let row = *touched.start();
    if row != *touched.end() {
        return None;
    }
    let drawn = rows.get(row)?;
    let on_row = selected_on_row(&selection.range, row, drawn.text.len())?;
    let found = drawn.source_text(on_row.range).trim_end();
    (!found.is_empty()).then(|| found.to_owned())
}

/// What Copy takes: a Unified selection of both removed and added rows as `git diff` prints it,
/// else the selected text, a split side without its padding rows.
pub(crate) fn copied_text(rows: &[DiffRow], selection: &TextSelection) -> String {
    let range = &selection.range;
    let Some(touched) = touched_rows(range, rows.len()) else {
        return String::new();
    };
    let is_unified = !selection.column.is_split();
    // Unified's text runs on to the next row's start, and a
    // split side's stops at the last row it reaches into.
    let last_row = if is_unified {
        range.end.row
    } else {
        *touched.end()
    };
    let touched_rows = rows.get(touched).unwrap_or_default();
    let holds = |kind| touched_rows.iter().any(|row| row.kind == kind);
    if is_unified && holds(RowKind::Added) && holds(RowKind::Removed) {
        return touched_rows
            .iter()
            .map(|row| {
                let marker = match row.kind {
                    RowKind::Added => '+',
                    RowKind::Removed => '-',
                    RowKind::Context | RowKind::Padding => ' ',
                };
                format!("{marker}{}\n", row.source_text(0..row.text.len()))
            })
            .collect();
    }
    let pieces: Vec<&str> = (range.start.row..=last_row)
        .filter_map(|index| {
            let row = rows.get(index)?;
            if row.kind == RowKind::Padding {
                return None;
            }
            let on_row = selected_on_row(range, index, row.text.len())
                .map_or(0..0, |selected| selected.range);
            Some(row.source_text(on_row))
        })
        .collect();
    pieces.join("\n")
}

/// Where a pointer `y` below the first row's top lands: above the rows is the first one's start,
/// below them the last one's end, and across a row the place `offset_at_x` finds in its text.
pub(crate) fn point_at(
    rows: &[DiffRow],
    y: f32,
    row_height: f32,
    offset_at_x: impl FnOnce(&str) -> usize,
) -> TextPoint {
    let Some(last_row) = rows.len().checked_sub(1) else {
        return TextPoint::default();
    };
    if y < 0.0 {
        return TextPoint::default();
    }
    let row = (y / row_height).floor() as usize;
    match rows.get(row) {
        Some(drawn) => TextPoint {
            row,
            offset: offset_at_x(drawn.text.as_ref()).min(drawn.text.len()),
        },
        None => row_end(rows, last_row),
    }
}

/// The place between glyphs nearest `x`, from where each glyph starts and the
/// line's end; an earlier place wins a tie.
pub(crate) fn nearest_offset(
    glyph_starts: &[(usize, f32)],
    line_end: (usize, f32),
    x: f32,
) -> usize {
    glyph_starts
        .iter()
        .chain(std::iter::once(&line_end))
        .fold(None, |nearest: Option<(usize, f32)>, (offset, at)| {
            let distance = (x - at).abs();
            match nearest {
                Some((_, best)) if best <= distance => nearest,
                _ => Some((*offset, distance)),
            }
        })
        .map_or(0, |(offset, _)| offset)
}

/// The column under `x`, of `count` sharing `width` evenly.
pub(crate) fn column_at(x: f32, width: f32, count: usize) -> usize {
    let column_width = width / count.max(1) as f32;
    if column_width <= 0.0 || x <= 0.0 {
        return 0;
    }
    ((x / column_width).floor() as usize).min(count.saturating_sub(1))
}

/// `x` across the rows area as it falls on the text of column `index`, past
/// its gutter and scrolled sideways by `offset_x`.
pub(crate) fn text_x(
    x: f32,
    index: usize,
    width: f32,
    count: usize,
    gutter_width: f32,
    offset_x: f32,
) -> f32 {
    let column_width = width / count.max(1) as f32;
    x - column_width * index as f32 - gutter_width + offset_x
}

#[cfg(test)]
mod tests;
