//! The lines a drag down the gutter or a text selection picks, and their text.

use std::ops::RangeInclusive;

use multishell_core::model::review_comment::DiffSide;

use crate::files::diff::diff_rows::{DiffRow, RowKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LineSelection {
    pub(super) side: DiffSide,
    pub(super) lines: RangeInclusive<u32>,
}

/// From the row a drag starts on to where it ends, up or down. `column_side`
/// is a split column's; in Unified the start row picks it, so no range mixes two.
pub(crate) fn line_selection(
    rows: &[DiffRow],
    start: usize,
    end: usize,
    column_side: Option<DiffSide>,
) -> Option<LineSelection> {
    let last = rows.len().checked_sub(1)?;
    let picked = rows.get(start.min(end).min(last)..=start.max(end).min(last))?;
    let has_line = |row: &&DiffRow| row.kind != RowKind::Padding;
    let side_row = rows
        .get(start)
        .filter(has_line)
        .or_else(|| picked.iter().find(has_line))?;
    let wanted = column_side.unwrap_or(match side_row.kind {
        RowKind::Removed => DiffSide::Committed,
        _ => DiffSide::OnDisk,
    });
    // Unchanged lines alone, even in a split's left column, are the file on disk's.
    let holds_removed = picked.iter().any(|row| row.kind == RowKind::Removed);
    let side = if holds_removed {
        wanted
    } else {
        DiffSide::OnDisk
    };
    let numbers = || {
        picked
            .iter()
            .filter(|row| row.is_on(side))
            .filter_map(|row| row.number_on(side))
    };
    Some(LineSelection {
        side,
        lines: numbers().min()?..=numbers().max()?,
    })
}

/// The lines' text as `rows` hold it.
pub(super) fn quote_of(
    rows: &[DiffRow],
    side: DiffSide,
    lines: &RangeInclusive<u32>,
) -> Vec<String> {
    rows.iter()
        .filter(|row| row.is_on(side))
        .filter(|row| row.number_on(side).is_some_and(|it| lines.contains(&it)))
        .map(|row| row.line().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::diff::diff_rows::tests::patched_rows;

    fn picked(
        rows: &[DiffRow],
        start: usize,
        end: usize,
        column_side: Option<DiffSide>,
    ) -> Option<(DiffSide, RangeInclusive<u32>)> {
        line_selection(rows, start, end, column_side).map(|it| (it.side, it.lines))
    }

    #[test]
    fn the_row_a_drag_starts_on_picks_the_side_and_the_range_keeps_to_it() {
        let rows = patched_rows(&[" a", "-b", "-c", "+B", " d"]).unified;

        assert_eq!(
            picked(&rows, 1, 3, None),
            Some((DiffSide::Committed, 2..=3))
        );
        assert_eq!(picked(&rows, 3, 1, None), Some((DiffSide::OnDisk, 2..=2)));
        assert_eq!(picked(&rows, 0, 4, None), Some((DiffSide::OnDisk, 1..=3)));
    }

    #[test]
    fn a_splits_left_column_gives_removed_lines_or_the_disks_where_none_is_removed() {
        let split = patched_rows(&[" a", "-b", "+B", "+C"]).split.unwrap();
        let left = Some(DiffSide::Committed);

        assert_eq!(
            picked(&split.committed, 0, 1, left),
            Some((DiffSide::Committed, 1..=2))
        );
        assert_eq!(
            picked(&split.committed, 0, 0, left),
            Some((DiffSide::OnDisk, 1..=1))
        );
        assert_eq!(picked(&split.committed, 2, 2, left), None);
    }

    #[test]
    fn a_quote_is_its_sides_lines_as_the_file_holds_them() {
        let rows = patched_rows(&[" a", "-\tb", "+\tB", " c"]).unified;

        assert_eq!(quote_of(&rows, DiffSide::OnDisk, &(1..=2)), ["a", "\tB"]);
        assert_eq!(quote_of(&rows, DiffSide::Committed, &(2..=3)), ["\tb", "c"]);
    }
}
