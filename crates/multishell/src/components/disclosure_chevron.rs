//! The chevron a row that opens starts with, turned down while it is open.

use gpui::{Hsla, Svg, Transformation, percentage, prelude::*, px, svg};

use crate::icons::Icon;

/// A quarter turn down while what it collapses shows.
pub(crate) fn chevron_turn(is_expanded: bool) -> f32 {
    if is_expanded { 0.25 } else { 0.0 }
}

pub(crate) fn disclosure_chevron(turn: f32, size: f32, color: Hsla) -> Svg {
    svg()
        .path(Icon::ChevronRight.path())
        .size(px(size))
        .text_color(color)
        .with_transformation(Transformation::rotate(percentage(turn)))
}
