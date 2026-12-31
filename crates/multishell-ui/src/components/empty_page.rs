//! What a page with nothing to list says in its place.

use gpui::{App, Div, FontWeight, SharedString, Window, div, prelude::*, px, svg};

use super::screen_reader::ScreenReaderText;
use crate::appearance::Appearance;
use crate::icons::Icon;
use crate::line_breaks::name_fitted_to;
use crate::metrics::Metrics;
use crate::text_width::TextFace;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const ITEM_GAP: f32 = 10.0;
const PADDING: f32 = 24.0;
const TITLE_WEIGHT: FontWeight = FontWeight::SEMIBOLD;

/// `name` for the title of a page `width` wide, kept to one line where it fits.
pub fn name_in_title(name: &str, width: f32, window: &Window, cx: &App) -> String {
    let size = cx.global::<Appearance>().metrics.body_size();
    let face = TextFace::Interface(TITLE_WEIGHT);
    name_fitted_to(width - 2.0 * PADDING, name, face, size, window, cx)
}

/// Filling a column; `section` is the area it sits in.
pub fn empty_page(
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
                .font_weight(TITLE_WEIGHT)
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
