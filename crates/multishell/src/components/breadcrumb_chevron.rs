//! The chevron between a project's name and its worktree's.

use gpui::{Hsla, Svg, prelude::*, px, svg};

use crate::icons::Icon;

/// SF Symbols draws this chevron past its point size, in a box narrower than it.
const DRAWN_SCALE: f32 = 1.15;
const WIDTH_SCALE: f32 = 0.75;

pub(crate) fn breadcrumb_chevron(size: f32, color: Hsla) -> Svg {
    let drawn = size * DRAWN_SCALE;
    svg()
        .flex_none()
        .path(Icon::ChevronRight.path())
        .size(px(drawn))
        .mx(px((breadcrumb_chevron_width(size) - drawn) / 2.0))
        .text_color(color)
}

pub(crate) fn breadcrumb_chevron_width(size: f32) -> f32 {
    size * WIDTH_SCALE
}
