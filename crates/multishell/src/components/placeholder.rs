//! The detail area with no terminal in it: a symbol, a title and a caption,
//! then whatever the caller puts under them.

use gpui::{Div, FontWeight, SharedString, Svg, div, prelude::*, px, relative, svg};

use super::block_button::BlockButtonColors;
use super::screen_reader::ScreenReaderText;
use crate::icons::Icon;
use crate::metrics::TEXT_LINE_HEIGHT;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

// The placeholder's sizes are fixed, not the UI font's.
const SYMBOL_SIZE: f32 = 40.0;
const SYMBOL_GAP: f32 = 20.0;
pub(crate) const TITLE_SIZE: f32 = 18.0;
const CAPTION_GAP: f32 = 6.0;
const CAPTION_SIZE: f32 = 13.0;
const CAPTION_MAX_WIDTH: f32 = 380.0;
pub(crate) const PADDING: f32 = 48.0;

/// `aspect_ratio` is the symbol's width over its height.
pub(crate) fn placeholder_symbol(symbol: Icon, aspect_ratio: f32, theme: &Theme) -> Svg {
    svg()
        .path(symbol.path())
        .flex_none()
        .w(px(SYMBOL_SIZE * aspect_ratio))
        .h(px(SYMBOL_SIZE))
        .text_color(
            theme.interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::Detail),
        )
}

pub(crate) fn placeholder(
    symbol: impl IntoElement,
    title: String,
    caption: String,
    theme: &Theme,
) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    div()
        .size_full()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(PADDING))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .bg(color(InterfaceColorKey::Background))
        .child(symbol)
        .child(
            div()
                .id("placeholder-title")
                .debug_selector(|| "placeholder-title".to_owned())
                .flex_none()
                .reads_as(title.clone())
                .mt(px(SYMBOL_GAP))
                .max_w_full()
                .text_center()
                .text_size(px(TITLE_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(title)),
        )
        .child(
            div()
                .id("placeholder-caption")
                .flex_none()
                .reads_as(caption.clone())
                .mt(px(CAPTION_GAP))
                .max_w(px(CAPTION_MAX_WIDTH))
                .text_center()
                .text_size(px(CAPTION_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(caption)),
        )
}

pub(crate) fn placeholder_button_colors(theme: &Theme) -> BlockButtonColors {
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    BlockButtonColors {
        background: color(InterfaceColorKey::BlockBackground),
        border: color(InterfaceColorKey::Border),
        text: color(InterfaceColorKey::TextSecondary),
        hovered_text: color(InterfaceColorKey::Text),
    }
}
