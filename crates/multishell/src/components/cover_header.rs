//! The header of what stands in for a worktree's tabs, as tall as the title
//! bar's band: its name and a line summing it up, the caller adding controls.

use gpui::{Div, FontWeight, Hsla, Stateful, div, prelude::*, px};

use super::screen_reader::read_text;
use super::title_bar::TitleBarElement;
use crate::metrics::{HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const GAP: f32 = 8.0;

pub(crate) fn cover_header(
    id: &'static str,
    title: String,
    summary: String,
    summary_color: Hsla,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .acts_as_title_bar()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .h(px(HEADER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .bg(color(InterfaceColorKey::Background))
        .child(
            read_text("title", title)
                .flex_none()
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text)),
        )
        .child(
            read_text("summary", summary)
                .min_w_0()
                .truncate()
                .text_size(px(metrics.caption()))
                .text_color(summary_color),
        )
        .child(div().flex_1().min_w(px(GAP)))
}
