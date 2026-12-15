//! How much of a path a narrow row draws: the whole, a tail, or nothing, as
//! Swift's TruncatedOrHiddenText did.

use gpui::{Div, div, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PathFit {
    Whole,
    /// Cut at its start to this width.
    Truncated(f32),
    Hidden,
}

impl PathFit {
    /// The box to draw the path in, or `None` where it hides.
    pub(crate) fn path_box(self) -> Option<Div> {
        match self {
            PathFit::Whole => Some(div().flex_none()),
            PathFit::Truncated(room) => Some(
                div()
                    .flex_none()
                    .w(px(room))
                    .overflow_hidden()
                    .text_ellipsis_start(),
            ),
            PathFit::Hidden => None,
        }
    }
}

/// The path whole where it fits `room`, cut at its start down to `floor`, else
/// hidden; widths include its inset.
pub(crate) fn path_fit(room: f32, path_width: f32, floor: f32) -> PathFit {
    if path_width <= room {
        PathFit::Whole
    } else if room >= floor {
        PathFit::Truncated(room)
    } else {
        PathFit::Hidden
    }
}

/// Below this the path hides: about eight letters at `size`, where less
/// reads as noise.
pub(crate) fn truncated_path_floor(size: f32) -> f32 {
    size * 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_whole_where_it_fits_cut_at_its_start_to_the_floor_then_hidden() {
        assert_eq!(path_fit(300.0, 200.0, 80.0), PathFit::Whole);
        assert_eq!(path_fit(120.0, 200.0, 80.0), PathFit::Truncated(120.0));
        assert_eq!(path_fit(79.0, 200.0, 80.0), PathFit::Hidden);
    }

    #[test]
    fn the_hidden_path_floor_is_eight_letters_at_its_size() {
        assert_eq!(truncated_path_floor(11.0), 88.0);
    }
}
