//! How wide the sidebar may be dragged in a window of a given width.

use std::ops::RangeInclusive;

pub(crate) const MINIMUM_SIDEBAR_WIDTH: f32 = 180.0;
/// Where a machine that has never moved the divider starts.
pub(crate) const INITIAL_SIDEBAR_WIDTH: f32 = 248.0;

/// At most half the window, as the Files panel will take half of its own; a
/// window too narrow keeps the sidebar's minimum.
pub(crate) fn sidebar_width_range(window_width: f32) -> RangeInclusive<f32> {
    MINIMUM_SIDEBAR_WIDTH..=MINIMUM_SIDEBAR_WIDTH.max(window_width / 2.0)
}

/// Where a drag leaves the sidebar, `start` being its width as the drag
/// began, held to what the window has room for now.
pub(crate) fn dragged_sidebar_width(
    start: f32,
    translation: f32,
    range: RangeInclusive<f32>,
) -> f32 {
    let (least, most) = range.into_inner();
    (start.clamp(least, most) + translation).clamp(least, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_window_lets_the_sidebar_reach_half_of_it() {
        assert_eq!(sidebar_width_range(1280.0), 180.0..=640.0);
    }

    #[test]
    fn a_window_too_narrow_for_the_minimum_keeps_the_minimum() {
        assert_eq!(sidebar_width_range(300.0), 180.0..=180.0);
    }

    #[test]
    fn a_drag_moves_the_edge_by_the_pointers_travel_within_the_range() {
        let range = sidebar_width_range(1280.0);
        assert_eq!(dragged_sidebar_width(248.0, 40.0, range.clone()), 288.0);
        assert_eq!(dragged_sidebar_width(248.0, -200.0, range.clone()), 180.0);
        assert_eq!(dragged_sidebar_width(248.0, 900.0, range), 640.0);
    }

    #[test]
    fn a_drag_from_a_width_the_window_has_since_outgrown_starts_from_the_range() {
        let range = sidebar_width_range(600.0);
        assert_eq!(dragged_sidebar_width(500.0, -10.0, range), 290.0);
    }
}
