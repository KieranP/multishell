//! The room between a row's text and what stands at its end, and which text gives way first.

use gpui::{Div, div, prelude::*, px};

/// So far over a neighbour's 1 that the neighbour gives up nothing until this text is gone: even a
/// hundredth of a point would end it in an ellipsis.
pub const CUT_FIRST_SHRINK: f32 = 1e9;

/// A child of its own, so a row's gap stands on both sides of it and cut text
/// stops that far short of what follows.
pub fn spacer(least_width: f32) -> Div {
    div().flex_1().min_w(px(least_width))
}
