//! A row of glyphs choosing a panel's page, the chosen one underlined along
//! the band's foot.

use gpui::{Div, Hsla, Role, SharedString, div, prelude::*, px};

use super::ClickHandler;
use super::glyph_button::{GlyphButtonColors, glyph_button};
use super::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{HEADER_GLYPH_BUTTON_GAP, HEADER_GLYPH_BUTTON_SIDE};

const UNDERLINE_THICKNESS: f32 = 2.0;
/// How far in from the button's sides the underline starts and ends.
const UNDERLINE_INSET: f32 = 7.0;
const WAITING_DOT_SIDE: f32 = 5.0;
/// From the button's top right corner.
const WAITING_DOT_INSET: f32 = 5.0;

pub(crate) const WAITING_DOT_SELECTOR: &str = "glyph-tab-waiting-dot";

pub(crate) struct GlyphTab {
    pub(crate) icon: Icon,
    pub(crate) label: SharedString,
    pub(crate) is_chosen: bool,
    /// What waits on the page, said with its name and drawn as a dot.
    pub(crate) waiting: Option<SharedString>,
    pub(crate) on_click: ClickHandler,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphTabColors {
    pub(crate) glyph: Hsla,
    pub(crate) chosen_glyph: Hsla,
    pub(crate) underline: Hsla,
    pub(crate) hover_fill: Hsla,
    pub(crate) waiting_dot: Hsla,
}

/// As tall as the band it sits in, so the underline runs along its foot.
pub(crate) fn glyph_tabs(id: &'static str, tabs: Vec<GlyphTab>, colors: GlyphTabColors) -> Div {
    let tabs = tabs.into_iter().enumerate().map(|(index, tab)| {
        let glyph = if tab.is_chosen {
            colors.chosen_glyph
        } else {
            colors.glyph
        };
        let on_click = tab.on_click;
        let spoken = match &tab.waiting {
            Some(waiting) => SharedString::from(format!("{}, {waiting}", tab.label)),
            None => tab.label.clone(),
        };
        let waiting_dot = tab.waiting.is_some().then(|| {
            div()
                .debug_selector(|| WAITING_DOT_SELECTOR.to_owned())
                .absolute()
                .top(px(WAITING_DOT_INSET))
                .right(px(WAITING_DOT_INSET))
                .size(px(WAITING_DOT_SIDE))
                .rounded_full()
                .bg(colors.waiting_dot)
        });
        let button = glyph_button(
            SharedString::from(format!("{id}-{index}")),
            tab.icon,
            GlyphButtonColors {
                glyph,
                hovered_glyph: colors.chosen_glyph,
                hover_fill: colors.hover_fill,
            },
        )
        .role(Role::Tab)
        .aria_label(spoken)
        .aria_selected(tab.is_chosen)
        .with_tooltip(tab.label)
        .on_click(move |event, window, cx| on_click(event, window, cx));
        let underline = tab.is_chosen.then(|| {
            div()
                .absolute()
                .bottom_0()
                .left(px(UNDERLINE_INSET))
                .right(px(UNDERLINE_INSET))
                .h(px(UNDERLINE_THICKNESS))
                .bg(colors.underline)
        });
        div()
            .relative()
            .flex()
            .items_center()
            .w(px(HEADER_GLYPH_BUTTON_SIDE))
            .h_full()
            .child(div().relative().child(button).children(waiting_dot))
            .children(underline)
    });
    div()
        .flex()
        .flex_row()
        .h_full()
        .gap(px(HEADER_GLYPH_BUTTON_GAP))
        .children(tabs)
}
