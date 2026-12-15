//! A text button on a block of colour with a hairline edge, an optional glyph
//! before its label; the detail area's placeholders and stages use it.

use gpui::{Div, ElementId, Hsla, SharedString, Stateful, div, prelude::*, px, svg};

use crate::icons::Icon;
use crate::metrics::HAIRLINE_THICKNESS;

// Fixed, not the UI font's, as the placeholders around it are.
const BUTTON_HEIGHT: f32 = 28.0;
const BUTTON_CORNER_RADIUS: f32 = 7.0;
pub(crate) const BUTTON_TEXT_SIZE: f32 = 13.0;
const BUTTON_ICON_GAP: f32 = 7.0;
const BUTTON_SIDE_PADDING: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct BlockButtonColors {
    pub(crate) background: Hsla,
    /// The block alone stands barely off the ground in several themes.
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
    pub(crate) hovered_text: Hsla,
}

/// A glyph before the label, at this width beside the text's height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ButtonGlyph {
    pub(crate) icon: Icon,
    pub(crate) width: f32,
}

pub(crate) fn block_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: Option<ButtonGlyph>,
    colors: BlockButtonColors,
) -> Stateful<Div> {
    let id = id.into();
    div()
        .id(ElementId::from(id.clone()))
        .group(id.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(BUTTON_ICON_GAP))
        .h(px(BUTTON_HEIGHT))
        .px(px(BUTTON_SIDE_PADDING))
        .rounded(px(BUTTON_CORNER_RADIUS))
        .bg(colors.background)
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.border)
        .text_size(px(BUTTON_TEXT_SIZE))
        .text_color(colors.text)
        .hover(|button| button.text_color(colors.hovered_text))
        .when_some(glyph, |button, glyph| {
            button.child(
                svg()
                    .path(glyph.icon.path())
                    .w(px(glyph.width))
                    .h(px(BUTTON_TEXT_SIZE))
                    .text_color(colors.text)
                    .group_hover(id, |it| it.text_color(colors.hovered_text)),
            )
        })
        .child(label.into())
}
