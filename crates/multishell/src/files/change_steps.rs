//! The bar's arrows, which step from change to change; see
//! Docs/design/files/file-tabs.md.

use std::ops::Range;

use multishell_core::shared::cycle_direction::CycleDirection;

use super::diff_rows::RowKind;

/// What a step leaves above the change it lands on, so it reads in place.
pub(crate) const CONTEXT_ROWS_ABOVE_A_CHANGE: usize = 3;

/// Each run of rows other than context, a split side's padding included, so a
/// removal is a stop in either layout.
pub(crate) fn changes(kinds: impl Iterator<Item = RowKind>) -> Vec<Range<usize>> {
    let mut changes: Vec<Range<usize>> = Vec::new();
    for (row, kind) in kinds.enumerate() {
        if !kind.is_change() {
            continue;
        }
        match changes.last_mut() {
            Some(last) if last.end == row => last.end = row + 1,
            _ => changes.push(row..row + 1),
        }
    }
    changes
}

/// The change a step lands on, counting from `origin`, the change last
/// stepped to or the first row in view; `None` counts from before the first row.
pub(crate) fn step(
    changes: &[Range<usize>],
    origin: Option<usize>,
    direction: CycleDirection,
) -> Option<usize> {
    match (direction, origin) {
        (CycleDirection::Next, None) => changes.first().map(|change| change.start),
        (CycleDirection::Next, Some(origin)) => {
            let index = changes.partition_point(|change| change.start <= origin);
            changes.get(index).map(|change| change.start)
        }
        (CycleDirection::Previous, None) => None,
        (CycleDirection::Previous, Some(origin)) => {
            let index = changes.partition_point(|change| change.start < origin);
            index
                .checked_sub(1)
                .and_then(|index| changes.get(index))
                .map(|change| change.start)
        }
    }
}

/// The rows of the change starting at `start`, which the view boxes.
pub(crate) fn change_at(changes: &[Range<usize>], start: usize) -> Option<Range<usize>> {
    changes.iter().find(|change| change.start == start).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use RowKind::*;

    #[test]
    fn a_change_is_a_run_of_rows_other_than_context_padding_included() {
        let kinds = [Context, Removed, Padding, Context, Added, Context];

        assert_eq!(changes(kinds.into_iter()), [1..3, 4..5]);
    }

    #[test]
    fn a_step_down_from_the_opening_caret_lands_on_a_change_on_the_first_row() {
        let found = changes([Added, Added].into_iter());

        assert_eq!(step(&found, None, CycleDirection::Next), Some(0));
        assert_eq!(step(&found, None, CycleDirection::Previous), None);
    }

    #[test]
    fn steps_stop_at_either_end() {
        let found = [2..3, 8..10];

        assert_eq!(step(&found, Some(2), CycleDirection::Next), Some(8));
        assert_eq!(step(&found, Some(8), CycleDirection::Next), None);
        assert_eq!(step(&found, Some(8), CycleDirection::Previous), Some(2));
        assert_eq!(step(&found, Some(2), CycleDirection::Previous), None);
    }

    #[test]
    fn a_step_from_a_row_scrolled_to_counts_from_that_row() {
        let found = [2..3, 8..10, 20..21];

        assert_eq!(step(&found, Some(5), CycleDirection::Next), Some(8));
        assert_eq!(step(&found, Some(5), CycleDirection::Previous), Some(2));
    }
}
