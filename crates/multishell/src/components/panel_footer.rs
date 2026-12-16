//! The band along a side panel's foot that says what it lists.

use gpui::{Div, Hsla, SharedString, div, prelude::*, px};

use crate::metrics::{HAIRLINE_THICKNESS, Metrics, PANEL_FOOTER_HEIGHT, PANEL_SIDE_INSET};

const ITEM_GAP: f32 = 8.0;

/// Empty; the caller adds what it says.
pub(crate) fn panel_footer(border: Hsla, text: Hsla, metrics: Metrics) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .h(px(PANEL_FOOTER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .border_t(px(HAIRLINE_THICKNESS))
        .border_color(border)
        .text_size(px(metrics.caption()))
        .text_color(text)
        .overflow_hidden()
        .whitespace_nowrap()
}

/// A part of the footer's text that gives way where the band is too narrow.
pub(crate) fn truncated_footer_text(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into())
}
