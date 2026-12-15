//! A glyph a panel's header carries as a button, its square filled on hover.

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

/// `id` names the button and its hover group.
pub(crate) fn glyph_button(
    id: impl Into<SharedString>,
    icon: Icon,
    colors: GlyphButtonColors,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    div()
        .id(id.clone())
        .keeps_clicks_from_title_bar()
        .group(id.clone())
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(HEADER_GLYPH_BUTTON_SIDE))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(move |button| button.bg(colors.hover_fill))
        .child(
            svg()
                .path(icon.path())
                .size(px(HEADER_GLYPH_SIDE))
                .text_color(colors.glyph)
                .group_hover(id, move |glyph| glyph.text_color(colors.hovered_glyph)),
        )
}
