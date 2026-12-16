//! What the detail area shows with nothing to show: a symbol, a title, a
//! caption, and the buttons that get out of it.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, svg};

use super::block_button::BlockButtonColors;
use super::screen_reader::ScreenReaderText;
use crate::icons::Icon;
use crate::metrics::PLACEHOLDER_FOOTER_GAP;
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
pub(crate) fn placeholder(
    symbol: Icon,
    aspect_ratio: f32,
    title: String,
    caption: String,
    buttons: Option<Div>,
    theme: &Theme,
) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(PADDING))
        .bg(color(InterfaceColorKey::Background))
        .child(
            svg()
                .path(symbol.path())
                .flex_none()
                .w(px(SYMBOL_SIZE * aspect_ratio))
                .h(px(SYMBOL_SIZE))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            div()
                .id("placeholder-title")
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
                .reads_as(caption.clone())
                .mt(px(CAPTION_GAP))
                .max_w(px(CAPTION_MAX_WIDTH))
                .text_center()
                .text_size(px(CAPTION_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(caption)),
        )
        .children(buttons.map(|buttons| buttons.mt(px(PLACEHOLDER_FOOTER_GAP))))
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
