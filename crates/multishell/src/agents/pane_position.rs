//! Which pane of a split tab a card or row is: the split glyph and its number.

use gpui::{AnyElement, Hsla, SharedString, div, prelude::*, px, svg};

use crate::appearance::{MEDIUM_WEIGHT, MONOSPACED_FAMILY};
use crate::icons::{Icon, SPLIT_ASPECT_RATIO};
use crate::metrics::Metrics;
use crate::text_width::{TextFace, TextWidth};

const POSITION_GAP: f32 = 2.0;
/// The empty side SF Symbols leaves each side of the glyph.
const GLYPH_SIDE_SPACE: f32 = 0.75;

pub(crate) fn position_badge(number: usize, color: Hsla, metrics: Metrics) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(POSITION_GAP))
        .font_family(MONOSPACED_FAMILY)
        .font_weight(MEDIUM_WEIGHT)
        .text_size(px(metrics.small()))
        .text_color(color)
        .child(
            svg()
                .path(Icon::SplitRight.path())
                .w(px(metrics.small() * SPLIT_ASPECT_RATIO))
                .h(px(metrics.small()))
                .mx(px(GLYPH_SIDE_SPACE))
                .text_color(color),
        )
        .child(SharedString::from(number.to_string()))
        .into_any_element()
}

pub(crate) fn position_badge_width(number: usize, metrics: Metrics, width_of: TextWidth) -> f32 {
    metrics.small() * SPLIT_ASPECT_RATIO
        + 2.0 * GLYPH_SIDE_SPACE
        + POSITION_GAP
        + width_of(&number.to_string(), TextFace::Monospaced, metrics.small())
}
