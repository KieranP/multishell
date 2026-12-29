//! The bar's arrows, which step from change to change; see
//! docs/design/files/file-tabs.md.

use std::ops::Range;

use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::bar_refusal::BarRefusal;
use super::diff_rows::RowKind;

/// What a step leaves above the change it lands on, so it reads in place.
pub(crate) const CONTEXT_ROWS_ABOVE_A_CHANGE: usize = 3;

/// Fewer in a view too short for them and the change.
pub(crate) fn rows_above_a_change(view_height: f32, row_height: f32) -> usize {
    let rows_in_view = (view_height / row_height) as usize;
    CONTEXT_ROWS_ABOVE_A_CHANGE.min(rows_in_view.saturating_sub(1))
}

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

/// Where a step counts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepOrigin {
    /// A row in view the user is at, so a change there is not the next one.
    At(usize),
    /// The first row in view, where a change is still to be stepped to.
    TopOfView(usize),
}

/// The change last stepped to, else the selection's row, whichever is in
/// view, else the top: a scroll by hand then a step goes on from what is read.
pub(crate) fn step_origin(
    stepped: Option<usize>,
    selected: Option<usize>,
    in_view: &Range<usize>,
) -> StepOrigin {
    [stepped, selected]
        .into_iter()
        .flatten()
        .find(|row| in_view.contains(row))
        .map_or(StepOrigin::TopOfView(in_view.start), StepOrigin::At)
}

/// The start of the change a step lands on.
pub(crate) fn step(
    changes: &[Range<usize>],
    origin: StepOrigin,
    direction: CycleDirection,
) -> Option<usize> {
    let is_before = |change: &Range<usize>| match (origin, direction) {
        (StepOrigin::At(row), CycleDirection::Next) => change.start <= row,
        (StepOrigin::At(row) | StepOrigin::TopOfView(row), _) => change.start < row,
    };
    let index = changes.partition_point(is_before);
    let landed = match direction {
        CycleDirection::Next => changes.get(index),
        CycleDirection::Previous => changes.get(index.checked_sub(1)?),
    };
    landed.map(|change| change.start)
}

/// Which of the bar's arrows are lit, one with nowhere to go being greyed out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LitArrows {
    pub(crate) can_go_up: bool,
    pub(crate) can_go_down: bool,
}

impl LitArrows {
    pub(crate) fn at(origin: StepOrigin, changes: &[Range<usize>]) -> LitArrows {
        LitArrows {
            can_go_up: step(changes, origin, CycleDirection::Previous).is_some(),
            can_go_down: step(changes, origin, CycleDirection::Next).is_some(),
        }
    }
}

pub(crate) fn refusal_past_the_ends(
    lit_arrows: LitArrows,
    direction: CycleDirection,
) -> Option<BarRefusal> {
    let is_lit = match direction {
        CycleDirection::Previous => lit_arrows.can_go_up,
        CycleDirection::Next => lit_arrows.can_go_down,
    };
    (!is_lit).then_some(BarRefusal::NoChangeThatWay)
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
    fn a_step_down_from_the_top_lands_on_a_change_on_the_first_row() {
        let found = changes([Added, Added].into_iter());
        let top = StepOrigin::TopOfView(0);

        assert_eq!(step(&found, top, CycleDirection::Next), Some(0));
        assert_eq!(step(&found, top, CycleDirection::Previous), None);
    }

    #[test]
    fn steps_stop_at_either_end() {
        let found = [2..3, 8..10];

        assert_eq!(
            step(&found, StepOrigin::At(2), CycleDirection::Next),
            Some(8)
        );
        assert_eq!(step(&found, StepOrigin::At(8), CycleDirection::Next), None);
        assert_eq!(
            step(&found, StepOrigin::At(8), CycleDirection::Previous),
            Some(2)
        );
        assert_eq!(
            step(&found, StepOrigin::At(2), CycleDirection::Previous),
            None
        );
    }

    #[test]
    fn a_step_is_refused_only_where_the_arrow_that_way_is_greyed_out() {
        let found = [2..3, 8..10];
        let at_the_first = LitArrows::at(StepOrigin::At(2), &found);
        let at_the_last = LitArrows::at(StepOrigin::At(8), &found);

        assert_eq!(
            refusal_past_the_ends(at_the_first, CycleDirection::Previous),
            Some(BarRefusal::NoChangeThatWay)
        );
        assert_eq!(
            refusal_past_the_ends(at_the_first, CycleDirection::Next),
            None
        );
        assert_eq!(
            refusal_past_the_ends(at_the_last, CycleDirection::Next),
            Some(BarRefusal::NoChangeThatWay)
        );
    }

    #[test]
    fn a_view_too_short_for_three_rows_and_the_change_keeps_the_rows_it_has_room_for() {
        assert_eq!(rows_above_a_change(400.0, 17.0), 3);
        assert_eq!(rows_above_a_change(60.0, 17.0), 2);
        assert_eq!(rows_above_a_change(10.0, 17.0), 0);
        assert_eq!(rows_above_a_change(-28.0, 17.0), 0);
    }

    #[test]
    fn a_step_from_a_row_scrolled_to_counts_from_that_row() {
        let found = [2..3, 8..10, 20..21];

        assert_eq!(
            step(&found, StepOrigin::At(5), CycleDirection::Next),
            Some(8)
        );
        assert_eq!(
            step(&found, StepOrigin::At(5), CycleDirection::Previous),
            Some(2)
        );
    }

    #[test]
    fn a_step_counts_from_the_change_stepped_to_then_the_selection_then_the_top_in_view() {
        assert_eq!(
            step_origin(Some(12), Some(15), &(10..20)),
            StepOrigin::At(12)
        );
        assert_eq!(
            step_origin(Some(30), Some(15), &(10..20)),
            StepOrigin::At(15)
        );
        assert_eq!(
            step_origin(Some(30), Some(2), &(10..20)),
            StepOrigin::TopOfView(10)
        );
    }

    #[test]
    fn a_change_at_the_top_of_the_view_is_the_next_one_until_stepped_to() {
        let found = [2..3, 8..10, 20..21];

        assert_eq!(
            step(&found, StepOrigin::TopOfView(8), CycleDirection::Next),
            Some(8)
        );
        assert_eq!(
            step(&found, StepOrigin::At(8), CycleDirection::Next),
            Some(20)
        );
        assert_eq!(
            step(&found, StepOrigin::TopOfView(8), CycleDirection::Previous),
            Some(2)
        );
    }
}
