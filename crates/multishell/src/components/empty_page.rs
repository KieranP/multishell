//! What a page with nothing to list says in its place.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, svg};

use super::screen_reader::ScreenReaderText;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const ITEM_GAP: f32 = 10.0;
const PADDING: f32 = 24.0;

/// Filling a column; `section` is the area it sits in.
pub(crate) fn empty_page(
    icon: Icon,
    title: String,
    detail: Option<String>,
    section: InterfaceSection,
    theme: &Theme,
    metrics: Metrics,
) -> Div {
    let color = |key| theme.interface_color(key, section);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(ITEM_GAP))
        .p(px(PADDING))
        .text_center()
        .child(
            svg()
                .debug_selector(|| "empty-page-glyph".to_owned())
                .path(icon.thin_path())
                .size(px(metrics.body_size() * 2.0))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            div()
                .id("empty-page-title")
                .reads_as(title.clone())
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(title)),
        )
        .children(detail.map(|detail| {
            div()
                .id("empty-page-detail")
                .reads_as(detail.clone())
                .text_size(px(metrics.caption()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(detail))
        }))
}
