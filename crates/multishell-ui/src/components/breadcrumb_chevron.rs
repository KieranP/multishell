//! The chevron between a project's name and its worktree's.

use crate::components::icon_glyph::icon_glyph;
use gpui::{Hsla, Svg, prelude::*, px};

use crate::icons::Icon;

/// SF Symbols draws this chevron past its point size, in a box narrower than it.
const DRAWN_SCALE: f32 = 1.15;
const WIDTH_SCALE: f32 = 0.75;

pub fn breadcrumb_chevron(size: f32, color: Hsla) -> Svg {
    let drawn = size * DRAWN_SCALE;
    icon_glyph(Icon::ChevronRight, drawn, color)
        .mx(px((breadcrumb_chevron_width(size) - drawn) / 2.0))
}

pub fn breadcrumb_chevron_width(size: f32) -> f32 {
    size * WIDTH_SCALE
}
