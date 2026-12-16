//! A glyph as a button, its square filled and its glyph lit on hover.

use gpui::{Div, Hsla, SharedString, Stateful, div, prelude::*, px, svg};

use super::title_bar::TitleBarElement;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HEADER_GLYPH_BUTTON_SIDE, HEADER_GLYPH_SIDE};

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphButtonColors {
    pub(crate) glyph: Hsla,
    pub(crate) hovered_glyph: Hsla,
    pub(crate) hover_fill: Hsla,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphButtonSize {
    pub(crate) side: f32,
    pub(crate) glyph_side: f32,
}

/// One a panel's header carries. `id` names the button and its hover group.
pub(crate) fn glyph_button(
    id: impl Into<SharedString>,
    icon: Icon,
    colors: GlyphButtonColors,
) -> Stateful<Div> {
    let size = GlyphButtonSize {
        side: HEADER_GLYPH_BUTTON_SIDE,
        glyph_side: HEADER_GLYPH_SIDE,
    };
    sized_glyph_button(id, icon, size, colors).keeps_clicks_from_title_bar()
}

pub(crate) fn sized_glyph_button(
    id: impl Into<SharedString>,
    icon: Icon,
    size: GlyphButtonSize,
    colors: GlyphButtonColors,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    div()
        .id(id.clone())
        .group(id.clone())
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size.side))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(move |button| button.bg(colors.hover_fill))
        .child(
            svg()
                .path(icon.path())
                .size(px(size.glyph_side))
                .text_color(colors.glyph)
                .group_hover(id, move |glyph| glyph.text_color(colors.hovered_glyph)),
        )
}
