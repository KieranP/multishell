//! How wide the Files panel may be dragged beside a detail area of a given width.

use std::ops::RangeInclusive;

pub(crate) const MINIMUM_PANEL_WIDTH: f32 = 250.0;
/// Where a machine that has never moved the panel's edge starts.
pub(crate) const INITIAL_PANEL_WIDTH: f32 = 280.0;

/// At most half the area beside the sidebar, the panel included; an area
/// too narrow keeps the minimum.
pub(crate) fn panel_width_range(area_width: f32) -> RangeInclusive<f32> {
    MINIMUM_PANEL_WIDTH..=MINIMUM_PANEL_WIDTH.max(area_width / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel_widths::dragged_width;

    #[test]
    fn the_panel_takes_at_most_half_the_area_beside_the_sidebar() {
        assert_eq!(panel_width_range(2000.0), 250.0..=1000.0);
        assert_eq!(panel_width_range(600.0), 250.0..=300.0);
        assert_eq!(panel_width_range(100.0), 250.0..=250.0);
    }

    #[test]
    fn a_drag_of_its_left_edge_to_the_left_widens_the_panel() {
        let range = 220.0..=900.0;
        let growth = |pointer_travel: f32| -pointer_travel;
        assert_eq!(dragged_width(280.0, growth(-40.0), range.clone()), 320.0);
        assert_eq!(dragged_width(280.0, growth(900.0), range), 220.0);
    }
}
