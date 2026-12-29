//! Scrolling a card into view.

use std::ops::Range;

/// Where to scroll to so `span` shows, moving the least; its top where it is
/// taller than the view.
pub(crate) fn scroll_showing(span: Range<f32>, scrolled: f32, view_height: f32) -> f32 {
    span.start.min(scrolled.max(span.end - view_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_past_either_edge_scrolls_the_least_and_a_taller_one_shows_its_top() {
        assert_eq!(scroll_showing(100.0..150.0, 0.0, 120.0), 30.0);
        assert_eq!(scroll_showing(100.0..150.0, 60.0, 120.0), 60.0);
        assert_eq!(scroll_showing(100.0..150.0, 130.0, 120.0), 100.0);
        assert_eq!(scroll_showing(100.0..400.0, 0.0, 120.0), 100.0);
    }
}
