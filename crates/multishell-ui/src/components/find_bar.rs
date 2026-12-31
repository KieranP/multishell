//! The floating find bar over a searched view: its field, the match count,
//! the steps and the close. See docs/design/appearance/window-chrome.md.

use gpui::{Div, Entity, Hsla, Role, SharedString, div, prelude::*, px};

use super::ClickHandler;
use super::glyph_button::{GlyphButtonColors, GlyphButtonSize, sized_glyph_button};
use super::screen_reader::ScreenReaderText;
use super::text_field::TextField;
use super::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{FLOATING_PANEL_CORNER_RADIUS, FLOATING_PANEL_WELL_CORNER_RADIUS, Metrics};
use crate::text_width::tabular_digits;

/// A narrower view shrinks the field rather than drawing the bar past its edge.
const MAX_WIDTH: f32 = 340.0;
/// Part of the insets below, where GPUI adds it to them.
const BORDER_WIDTH: f32 = 1.0;
const PANEL_INSET: f32 = 7.0 - BORDER_WIDTH;
const WELL_SIDE_INSET: f32 = 10.0 - BORDER_WIDTH;
const ITEM_GAP: f32 = 4.0;
const WELL_ITEM_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct FindBarColors {
    pub background: Hsla,
    pub border: Hsla,
    pub field_background: Hsla,
    pub field_border: Hsla,
    pub count: Hsla,
    pub buttons: GlyphButtonColors,
}

/// What a step or close button says and does.
pub struct FindBarButton {
    pub label: String,
    pub on_click: ClickHandler,
}

/// The matches found, and which is selected, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchCount {
    pub selected: Option<usize>,
    pub total: usize,
}

impl MatchCount {
    /// `2/7`, `-/7` with none selected, or `0/0`.
    pub fn label(self) -> String {
        match (self.selected, self.total) {
            (Some(index), total) => format!("{}/{total}", index + 1),
            (None, 0) => "0/0".to_owned(),
            (None, total) => format!("-/{total}"),
        }
    }
}

pub struct FindBarCount {
    pub matches: MatchCount,
    pub spoken: String,
}

pub struct FindBarParts {
    pub field: Entity<TextField>,
    /// `None` before a find text.
    pub count: Option<FindBarCount>,
    pub previous: FindBarButton,
    pub next: FindBarButton,
    pub close: FindBarButton,
}

pub fn find_bar(parts: FindBarParts, colors: FindBarColors, metrics: Metrics) -> Div {
    let size = GlyphButtonSize {
        side: metrics.find_control_size(),
        glyph_side: metrics.find_glyph_side(),
        line_width: None,
    };
    let button = |id: &'static str, icon: Icon, button: FindBarButton| {
        let on_click = button.on_click;
        sized_glyph_button(id, icon, size, colors.buttons)
            .role(Role::Button)
            .aria_label(SharedString::from(button.label.clone()))
            .with_tooltip(button.label)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    };
    let count = parts.count.map(|count| {
        div()
            .id("find-count")
            .flex_none()
            .text_size(px(metrics.secondary()))
            .font_features(tabular_digits())
            .text_color(colors.count)
            .reads_as(count.spoken)
            .child(count.matches.label())
    });
    let well = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(WELL_ITEM_GAP))
        .h(px(metrics.find_control_size()))
        .px(px(WELL_SIDE_INSET))
        .rounded(px(FLOATING_PANEL_WELL_CORNER_RADIUS))
        .border(px(BORDER_WIDTH))
        .border_color(colors.field_border)
        .bg(colors.field_background)
        .text_size(px(metrics.body_size()))
        .child(div().flex_1().min_w_0().child(parts.field))
        .children(count);
    div()
        .w_full()
        .max_w(px(MAX_WIDTH))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .p(px(PANEL_INSET))
        .rounded(px(FLOATING_PANEL_CORNER_RADIUS))
        .border(px(BORDER_WIDTH))
        .border_color(colors.border)
        .bg(colors.background)
        .child(well)
        .child(button("find-previous", Icon::ChevronUp, parts.previous))
        .child(button("find-next", Icon::ChevronDown, parts.next))
        .child(button("find-close", Icon::Close, parts.close))
}
