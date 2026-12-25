//! The box a monospaced field of several lines fills: a hook script's, a commit
//! message's, a review comment's.

use gpui::{Div, Entity, Hsla, div, prelude::*, px};

use super::text_field::TextField;
use crate::appearance::code_font;
use crate::metrics::{HAIRLINE_THICKNESS, native_code_line_height};

const VERTICAL_INSET: f32 = 4.0;
/// An AppKit text view keeps its lines 5 pt in from its own sides.
const SIDE_INSET: f32 = VERTICAL_INSET + 5.0;
const CORNER_RADIUS: f32 = 5.0;

/// How tall a box is that shows `text_height` of its field's text.
pub fn text_editor_box_height(text_height: f32) -> f32 {
    text_height + 2.0 * VERTICAL_INSET
}

/// `field` is built to fill its height, and the caller sets the box's.
pub fn text_editor_box(
    field: Entity<TextField>,
    text_size: f32,
    fill: Hsla,
    border: Option<Hsla>,
) -> Div {
    let line = border.map(|color| {
        div()
            .absolute()
            .inset_0()
            .rounded(px(CORNER_RADIUS))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color)
    });
    div()
        .relative()
        .rounded(px(CORNER_RADIUS))
        .bg(fill)
        .font(code_font())
        .text_size(px(text_size))
        .line_height(px(native_code_line_height(text_size)))
        .children(line)
        .child(
            div()
                .absolute()
                .inset_0()
                .px(px(SIDE_INSET))
                .py(px(VERTICAL_INSET))
                .child(field),
        )
}
