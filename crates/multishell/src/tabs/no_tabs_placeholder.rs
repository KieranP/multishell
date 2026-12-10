//! A worktree with no tab: its symbol, a caption and a button for a shell.
//! Agents add a button each once they land; see tabs-and-groups/tab-strip.md.

use gpui::{Context, IntoElement, SharedString, div, prelude::*, px, svg};

use super::tab_area::TabArea;
use crate::appearance::Appearance;
use crate::icons::{Icon, TERMINAL_ASPECT_RATIO};
use crate::metrics::{HAIRLINE_THICKNESS, PLACEHOLDER_FOOTER_GAP};
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

// The placeholder's sizes are fixed, not the UI font's.
const SYMBOL_SIZE: f32 = 40.0;
/// The gap above the title, which names the worktree; the caption stands in
/// its place until worktrees land.
const SYMBOL_GAP: f32 = 20.0;
const CAPTION_SIZE: f32 = 13.0;
const CAPTION_MAX_WIDTH: f32 = 380.0;
const PADDING: f32 = 48.0;
const BUTTON_HEIGHT: f32 = 28.0;
const BUTTON_CORNER_RADIUS: f32 = 7.0;
const BUTTON_TEXT_SIZE: f32 = 13.0;
const BUTTON_ICON_GAP: f32 = 7.0;
const BUTTON_SIDE_PADDING: f32 = 12.0;
const BUTTON_GROUP: &str = "placeholder-button";

pub(super) fn render(cx: &mut Context<TabArea>) -> impl IntoElement + use<> {
    let theme = cx.global::<Appearance>().theme;
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    let resting = color(InterfaceColorKey::TextSecondary);
    let lit = color(InterfaceColorKey::Text);
    let shell_button = div()
        .id("new-shell-tab")
        .group(BUTTON_GROUP)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(BUTTON_ICON_GAP))
        .h(px(BUTTON_HEIGHT))
        .px(px(BUTTON_SIDE_PADDING))
        .mt(px(PLACEHOLDER_FOOTER_GAP))
        .rounded(px(BUTTON_CORNER_RADIUS))
        .bg(color(InterfaceColorKey::BlockBackground))
        // Its edge, as the block alone stands barely off the ground in several themes.
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(InterfaceColorKey::Border))
        .text_size(px(BUTTON_TEXT_SIZE))
        .text_color(resting)
        .hover(|button| button.text_color(lit))
        .child(
            svg()
                .path(Icon::Terminal.path())
                .w(px(BUTTON_TEXT_SIZE * TERMINAL_ASPECT_RATIO))
                .h(px(BUTTON_TEXT_SIZE))
                .text_color(resting)
                .group_hover(BUTTON_GROUP, |glyph| glyph.text_color(lit)),
        )
        .child(SharedString::from(t!("menu-new-shell-tab")))
        .on_click(cx.listener(|area, _, window, cx| area.open_tab(window, cx)));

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
                .path(Icon::Terminal.path())
                .w(px(SYMBOL_SIZE * TERMINAL_ASPECT_RATIO))
                .h(px(SYMBOL_SIZE))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            div()
                .mt(px(SYMBOL_GAP))
                .max_w(px(CAPTION_MAX_WIDTH))
                .text_center()
                .text_size(px(CAPTION_SIZE))
                .text_color(resting)
                .child(SharedString::from(t!("empty-no-terminals-shell-detail"))),
        )
        .child(shell_button)
}
