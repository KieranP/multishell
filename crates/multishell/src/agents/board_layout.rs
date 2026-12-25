//! How wide the board draws its columns, and when it scrolls instead: a
//! floor but no cap, as a card's message uses what width it is given.

use crate::tabs::TabStripLayout;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoardLayout {
    /// What every column is drawn at, exactly.
    pub(crate) column_width: f32,
    pub(crate) scrolls: bool,
}

impl BoardLayout {
    /// Columns share room as a strip's tabs do, with no cap; where a strip
    /// would draw its cap, nothing being measured yet, a column takes its floor.
    pub(crate) fn new(available: f32, count: usize, minimum: f32) -> BoardLayout {
        let share = TabStripLayout::new(available, count, minimum, f32::INFINITY);
        BoardLayout {
            column_width: if share.tab_width.is_finite() {
                share.tab_width
            } else {
                minimum.max(1.0)
            },
            scrolls: share.scrolls,
        }
    }
}

/// The room the columns have once the gaps and padding are taken off.
pub(crate) fn columns_room(width: f32, count: usize, gap: f32, padding: f32) -> f32 {
    if count == 0 || !width.is_finite() {
        return 0.0;
    }
    width - 2.0 * padding - (count - 1) as f32 * gap
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMUM: f32 = 208.0;

    fn layout(available: f32) -> BoardLayout {
        BoardLayout::new(available, 4, MINIMUM)
    }

    #[test]
    fn columns_share_the_room_evenly_above_their_floor() {
        assert_eq!(layout(1000.0).column_width, 250.0);
        assert!(!layout(1000.0).scrolls);
        assert_eq!(layout(2000.0).column_width, 500.0);
    }

    #[test]
    fn short_of_the_floor_the_columns_keep_it_and_scroll() {
        assert_eq!(layout(600.0).column_width, MINIMUM);
        assert!(layout(600.0).scrolls);
        assert_eq!(layout(832.0).column_width, MINIMUM);
        assert!(!layout(832.0).scrolls);
    }

    #[test]
    fn no_room_at_all_scrolls_at_the_floor() {
        for available in [0.0, -40.0] {
            assert_eq!(layout(available).column_width, MINIMUM);
            assert!(layout(available).scrolls);
        }
    }

    #[test]
    fn room_not_measured_yet_or_no_columns_draws_the_floor_without_scrolling() {
        assert_eq!(layout(f32::INFINITY).column_width, MINIMUM);
        assert!(!layout(f32::INFINITY).scrolls);
        assert_eq!(BoardLayout::new(1000.0, 0, MINIMUM).column_width, MINIMUM);
    }

    #[test]
    fn the_columns_room_is_the_width_less_the_padding_and_the_gaps_between() {
        assert_eq!(columns_room(1000.0, 4, 10.0, 12.0), 946.0);
        assert_eq!(columns_room(1000.0, 1, 10.0, 12.0), 976.0);
        assert_eq!(columns_room(1000.0, 0, 10.0, 12.0), 0.0);
        assert_eq!(columns_room(f32::INFINITY, 4, 10.0, 12.0), 0.0);
    }
}
