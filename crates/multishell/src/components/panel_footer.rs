//! The band along a side panel's foot that says what it lists.

use gpui::{Div, Hsla, div, prelude::*, px};

use crate::metrics::{HAIRLINE_THICKNESS, Metrics, PANEL_FOOTER_HEIGHT, PANEL_SIDE_INSET};

/// Empty; the caller adds what it says.
pub(crate) fn panel_footer(border: Hsla, text: Hsla, metrics: Metrics) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .h(px(PANEL_FOOTER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .border_t(px(HAIRLINE_THICKNESS))
        .border_color(border)
        .text_size(px(metrics.caption()))
        .text_color(text)
        .overflow_hidden()
        .whitespace_nowrap()
}
