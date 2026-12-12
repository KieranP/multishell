//! Where a row dragged over a list's row lands, before or after it, and the
//! line that shows it, shared by the sidebar's projects and Settings' actions.

use gpui::{Hsla, div, prelude::*, px};

const LINE_THICKNESS: f32 = 2.0;
const LINE_SIDE_INSET: f32 = 4.0;

/// From the midpoint on, the pointer is in the lower half; a row not yet
/// measured reads as its upper half.
pub(crate) fn is_in_lower_half(position: f32, length: f32) -> bool {
    length > 0.0 && position >= length / 2.0
}

/// Laid over the row, centred on its top or bottom edge.
pub(crate) fn insertion_line(is_after: bool, color: Hsla) -> impl IntoElement {
    let line = div()
        .absolute()
        .left(px(LINE_SIDE_INSET))
        .right(px(LINE_SIDE_INSET))
        .h(px(LINE_THICKNESS))
        .rounded_full()
        .bg(color);
    let shift = px(-LINE_THICKNESS / 2.0);
    if is_after {
        line.bottom(shift)
    } else {
        line.top(shift)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_before_the_midpoint_is_in_the_upper_half() {
        assert!(!is_in_lower_half(0.0, 100.0));
        assert!(!is_in_lower_half(49.9, 100.0));
    }

    #[test]
    fn the_midpoint_itself_is_the_lower_half() {
        assert!(is_in_lower_half(50.0, 100.0));
        assert!(is_in_lower_half(100.0, 100.0));
    }

    #[test]
    fn a_row_not_yet_measured_reads_as_the_upper_half() {
        assert!(!is_in_lower_half(30.0, 0.0));
    }
}
