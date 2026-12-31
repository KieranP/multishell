use gpui::{Hsla, Svg, prelude::*, px, svg};

use crate::icons::Icon;
use crate::picker_glyphs::PickerGlyph;

/// `height` tall and as wide as the icon's own shape.
pub fn icon_glyph(icon: Icon, height: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .flex_none()
        .w(px(height * icon.aspect_ratio()))
        .h(px(height))
        .text_color(color)
}

/// `side` square, as every glyph the picker offers is.
pub fn picker_glyph_drawing(glyph: PickerGlyph, side: f32, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(glyph.path)
        .flex_none()
        .size(px(side))
        .text_color(color.into())
}
