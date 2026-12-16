//! A text button on a block of colour with a hairline edge, an optional glyph
//! before its label; the detail area's placeholders and stages use it.

use gpui::{AnyElement, Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px};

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

/// Its id names its group too, for a glyph that lights with it, and finds it
/// in a test.
pub(crate) fn block_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: Option<AnyElement>,
    colors: BlockButtonColors,
) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    let label = label.into();
    div()
        .id(ElementId::from(id.clone()))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(label.clone())
        .group(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .whitespace_nowrap()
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
        .children(glyph)
        .child(label)
}
