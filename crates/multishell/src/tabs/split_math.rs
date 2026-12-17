//! The arithmetic of a split, panes or groups: how a length is shared by
//! weight, and how a divider drag trades weight between its two neighbours.

use gpui::{Bounds, Pixels};
use multishell_core::model::tabs::PaneNode;
use multishell_core::shared::id::SessionId;
use multishell_core::shared::layout::{SplitAxis, all_weights_usable, equal_weights};

/// The least a split gives one pane, read by the layout, by the band that
/// would make a group, and by a request's shares.
pub(crate) const MINIMUM_PANE_LENGTH: f64 = 80.0;
/// What a divider takes between two panes or two groups.
pub(crate) const SPLIT_DIVIDER_THICKNESS: f32 = 6.0;
/// The line drawn down a divider's middle.
pub(crate) const SPLIT_LINE_THICKNESS: f32 = 1.0;

/// What `count` panes share of `length` once their dividers are taken off.
pub(crate) fn available(length: f64, count: usize, divider: f64) -> f64 {
    (length - count.saturating_sub(1) as f64 * divider).max(0.0)
}

/// Each pane's length, `available` shared by weight, or evenly where the
/// weights sum to nothing.
pub(crate) fn sizes(weights: &[f64], available: f64) -> Vec<f64> {
    let total: f64 = weights.iter().sum();
    weights
        .iter()
        .map(|weight| {
            if total > 0.0 {
                available * (weight / total)
            } else {
                available / weights.len() as f64
            }
        })
        .collect()
}

/// The weights once the divider after `index` moves `translation` points, its
/// panes kept at `minimum` where there is room; unchanged for unusable input.
pub(crate) fn transferring(
    translation: f64,
    index: usize,
    weights: &[f64],
    available: f64,
    minimum: f64,
) -> Vec<f64> {
    let total: f64 = weights.iter().sum();
    if index + 1 >= weights.len() || available <= 0.0 || total <= 0.0 || !total.is_finite() {
        return weights.to_vec();
    }
    let per_point = total / available;
    let pair = weights[index] + weights[index + 1];
    let least = minimum * per_point;
    // Clamping a pair with no room for two minimums would force its midpoint,
    // and that would be saved as the layout.
    if pair < least * 2.0 {
        return weights.to_vec();
    }
    let first = (weights[index] + translation * per_point).clamp(least, pair - least);
    let mut updated = weights.to_vec();
    updated[index] = first;
    updated[index + 1] = pair - first;
    updated
}

/// Whether `length` halves and leaves both halves at the minimum: what a band
/// that would make a group asks before it offers itself.
pub(crate) fn can_halve(length: f64, minimum: f64, divider: f64) -> bool {
    [length, minimum, divider].iter().all(|it| it.is_finite()) && length - divider >= minimum * 2.0
}

/// The sides' lengths along `axis` as drawn, summed so the dividers between
/// them are left out; `None` where a pane is not drawn now.
pub(crate) fn drawn_length(
    sides: &[PaneNode],
    axis: SplitAxis,
    bounds_of: impl Fn(SessionId) -> Option<Bounds<Pixels>>,
) -> Option<f64> {
    let mut total = 0.0;
    for side in sides {
        let frames: Vec<Bounds<Pixels>> = side
            .session_ids()
            .into_iter()
            .map(&bounds_of)
            .collect::<Option<_>>()?;
        let span = frames
            .iter()
            .skip(1)
            .fold(*frames.first()?, |span, frame| span.union(frame));
        total += f64::from(match axis {
            SplitAxis::Horizontal => span.size.width,
            SplitAxis::Vertical => span.size.height,
        });
    }
    Some(total)
}

/// Why shares asked of a split cannot be laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ShareRefusal {
    WrongCount {
        expected: usize,
    },
    Unusable,
    /// One side would be narrower than a drag could make it.
    BelowMinimum,
}

/// One share a side, each leaving its side at least what a drag would where
/// `length` is known and has room for every side's least.
pub(crate) fn share_refusal(
    shares: &[f64],
    count: usize,
    length: Option<f64>,
) -> Option<ShareRefusal> {
    if shares.len() != count {
        return Some(ShareRefusal::WrongCount { expected: count });
    }
    if !all_weights_usable(shares) {
        return Some(ShareRefusal::Unusable);
    }
    let roomy = length.filter(|length| *length >= MINIMUM_PANE_LENGTH * count as f64)?;
    sizes(shares, roomy)
        .iter()
        .any(|size| *size < MINIMUM_PANE_LENGTH)
        .then_some(ShareRefusal::BelowMinimum)
}

/// `None` where the sides are even already, so there is nothing to save.
pub(crate) fn evened(weights: &[f64]) -> Option<Vec<f64>> {
    let first = weights.first()?;
    (weights.iter().any(|weight| weight != first)).then(|| equal_weights(weights.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_are_refused_for_a_wrong_count_an_unusable_value_or_a_side_below_the_minimum() {
        assert_eq!(
            share_refusal(&[1.0], 2, None),
            Some(ShareRefusal::WrongCount { expected: 2 })
        );
        assert_eq!(
            share_refusal(&[1.0, 0.0], 2, None),
            Some(ShareRefusal::Unusable)
        );
        assert_eq!(
            share_refusal(&[9.0, 1.0], 2, Some(600.0)),
            Some(ShareRefusal::BelowMinimum)
        );
        assert_eq!(share_refusal(&[3.0, 1.0], 2, Some(600.0)), None);
    }

    #[test]
    fn a_length_unknown_or_too_short_for_every_minimum_checks_only_the_shares() {
        assert_eq!(share_refusal(&[9.0, 1.0], 2, None), None);
        assert_eq!(share_refusal(&[9.0, 1.0], 2, Some(100.0)), None);
    }

    fn drag(translation: f64, weights: &[f64], available: f64, index: usize) -> Vec<f64> {
        transferring(translation, index, weights, available, 80.0)
    }

    fn are_close(lhs: &[f64], rhs: &[f64]) -> bool {
        lhs.len() == rhs.len() && lhs.iter().zip(rhs).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn moving_the_divider_trades_weight_between_its_two_panes_only() {
        let after = drag(100.0, &[1.0, 1.0, 1.0], 600.0, 0);
        assert_eq!(after, [1.5, 0.5, 1.0]);
        assert_eq!(after.iter().sum::<f64>(), 3.0);
    }

    #[test]
    fn neither_pane_goes_below_the_minimum() {
        assert!(are_close(
            &drag(1000.0, &[1.0, 1.0, 1.0], 600.0, 0),
            &[1.6, 0.4, 1.0]
        ));
        assert!(are_close(
            &drag(-1000.0, &[1.0, 1.0, 1.0], 600.0, 0),
            &[0.4, 1.6, 1.0]
        ));
    }

    #[test]
    fn a_length_too_short_to_halve_is_refused() {
        assert!(can_halve(166.0, 80.0, 6.0));
        assert!(!can_halve(165.0, 80.0, 6.0));
        assert!(!can_halve(0.0, 80.0, 6.0));
        assert!(!can_halve(f64::NAN, 80.0, 6.0));
    }

    #[test]
    fn a_pair_too_small_to_move_keeps_its_own_widths_rather_than_levelling() {
        let weights = [1.0, 0.5, 0.25, 0.25];
        assert_eq!(drag(1.0, &weights, 382.0, 1), weights);
        assert_eq!(drag(-400.0, &weights, 382.0, 1), weights);
    }

    #[test]
    fn invalid_input_is_returned_unchanged() {
        assert_eq!(drag(50.0, &[1.0, 1.0], 600.0, 1), [1.0, 1.0]);
        assert_eq!(drag(50.0, &[1.0, 1.0], 0.0, 0), [1.0, 1.0]);
        assert_eq!(drag(50.0, &[0.0, 0.0], 600.0, 0), [0.0, 0.0]);
        assert_eq!(drag(50.0, &[1.0], 600.0, 0), [1.0]);
    }

    #[test]
    fn a_drag_on_an_inner_divider_leaves_the_others_alone() {
        let after = drag(60.0, &[2.0, 1.0, 1.0], 600.0, 1);
        assert_eq!(after[0], 2.0);
        assert_eq!(after[1] + after[2], 2.0);
        assert!(after[1] > 1.0);
    }

    #[test]
    fn each_divider_comes_off_the_length_before_it_is_shared() {
        assert_eq!(available(606.0, 2, 6.0), 600.0);
        assert_eq!(available(612.0, 3, 6.0), 600.0);
        assert_eq!(available(600.0, 1, 6.0), 600.0);
        assert_eq!(available(4.0, 3, 6.0), 0.0);
    }

    #[test]
    fn panes_share_the_length_by_weight_and_evenly_where_the_weights_are_nothing() {
        assert_eq!(sizes(&[1.0, 3.0], 600.0), [150.0, 450.0]);
        assert_eq!(sizes(&[2.0, 2.0, 2.0], 600.0), [200.0, 200.0, 200.0]);
        assert_eq!(sizes(&[0.0, 0.0], 600.0), [300.0, 300.0]);
        assert!(sizes(&[], 600.0).is_empty());
    }

    #[test]
    fn sides_already_even_ask_for_no_write_though_they_are_not_ones() {
        assert_eq!(evened(&[2.0, 2.0, 2.0]), None);
        assert_eq!(evened(&[1.5, 0.5, 1.0]), Some(vec![1.0; 3]));
    }
}
