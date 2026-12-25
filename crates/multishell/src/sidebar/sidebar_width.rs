//! How wide the sidebar may be dragged in a window of a given width.

use std::ops::RangeInclusive;

pub(crate) const MINIMUM_SIDEBAR_WIDTH: f32 = 180.0;
/// Where a machine that has never moved the divider starts.
pub(crate) const INITIAL_SIDEBAR_WIDTH: f32 = 248.0;

/// At most half the room the Files panel's drawn width leaves, as the panel
/// takes half of its own; a window too narrow keeps the sidebar's minimum.
pub(crate) fn sidebar_width_range(window_width: f32, panel_width: f32) -> RangeInclusive<f32> {
    MINIMUM_SIDEBAR_WIDTH..=MINIMUM_SIDEBAR_WIDTH.max((window_width - panel_width) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_widths::dragged_width;

    #[test]
    fn the_sidebar_reaches_half_the_room_the_files_panel_leaves() {
        assert_eq!(sidebar_width_range(1280.0, 0.0), 180.0..=640.0);
        assert_eq!(sidebar_width_range(1000.0, 300.0), 180.0..=350.0);
    }

    #[test]
    fn a_window_too_narrow_for_the_minimum_keeps_the_minimum() {
        assert_eq!(sidebar_width_range(300.0, 0.0), 180.0..=180.0);
    }

    #[test]
    fn a_drag_moves_the_edge_by_the_pointers_travel_within_the_range() {
        let range = sidebar_width_range(1280.0, 0.0);
        assert_eq!(dragged_width(248.0, 40.0, range.clone()), 288.0);
        assert_eq!(dragged_width(248.0, -200.0, range.clone()), 180.0);
        assert_eq!(dragged_width(248.0, 900.0, range), 640.0);
    }

    #[test]
    fn a_drag_from_a_width_the_window_has_since_outgrown_starts_from_the_range() {
        let range = sidebar_width_range(600.0, 0.0);
        assert_eq!(dragged_width(500.0, -10.0, range), 290.0);
    }
}
