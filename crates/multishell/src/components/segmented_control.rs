//! A row of joined buttons, one of them chosen, as a two-way mode switch.

use gpui::{Div, Hsla, Role, SharedString, Toggled, div, prelude::*, px};

use super::ClickHandler;
use crate::metrics::HAIRLINE_THICKNESS;

const HEIGHT: f32 = 24.0;
const CORNER_RADIUS: f32 = 5.0;
const INSET: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentedControlColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) chosen_background: Hsla,
    pub(crate) text: Hsla,
    pub(crate) chosen_text: Hsla,
}

pub(crate) struct Segment {
    pub(crate) label: SharedString,
    pub(crate) is_chosen: bool,
    pub(crate) on_click: ClickHandler,
}

/// Each segment takes an equal share of the row.
pub(crate) fn segmented_control(
    id: &'static str,
    segments: Vec<Segment>,
    text_size: f32,
    colors: SegmentedControlColors,
) -> Div {
    let buttons = segments.into_iter().enumerate().map(|(index, segment)| {
        let (background, text) = match segment.is_chosen {
            true => (colors.chosen_background, colors.chosen_text),
            false => (colors.background, colors.text),
        };
        let on_click = segment.on_click;
        let selector = format!("segment {}", segment.label);
        div()
            .id((id, index))
            .debug_selector(move || selector)
            .role(Role::RadioButton)
            .aria_label(segment.label.clone())
            .aria_toggled(Toggled::from(segment.is_chosen))
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .h_full()
            .rounded(px(CORNER_RADIUS - INSET))
            .bg(background)
            .text_color(text)
            .child(segment.label)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    });
    div()
        .flex()
        .flex_row()
        .h(px(HEIGHT))
        .p(px(INSET))
        .gap(px(INSET))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.background)
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.border)
        .text_size(px(text_size))
        .children(buttons)
}
