//! AppKit's segmented control, for a sheet, which takes only light or dark from a theme.
//! `segmented_control` is the themed areas' own.

use gpui::{Div, Window, div, prelude::*, px};

use super::keyboard_control::KeyboardControl;
use super::segmented_control::{Segment, unstyled_segment};
use super::system_button::{
    CORNER_RADIUS, SystemButtonSize, SystemButtonStyle, system_button_colors,
};
use crate::theme::Theme;

/// Each segment has an equal share of the width.
pub fn system_segmented_control(
    id: &'static str,
    segments: Vec<Segment>,
    theme: &Theme,
    window: &Window,
) -> Div {
    let colors = |style| system_button_colors(style, theme.is_dark(), window.is_window_active());
    let face = SystemButtonSize::Regular.face();
    let plain = colors(SystemButtonStyle::Plain);
    let chosen = colors(SystemButtonStyle::Prominent);
    let buttons = segments.into_iter().enumerate().map(|(index, segment)| {
        let button = unstyled_segment(id, index, &segment);
        let on_click = segment.on_click;
        button
            .flex_1()
            .h_full()
            .rounded(px(CORNER_RADIUS))
            .text_color(plain.text)
            .when(segment.is_chosen, |button| {
                button.bg(chosen.fill).text_color(chosen.text)
            })
            .reached_by_tab_alone(CORNER_RADIUS)
            .on_click(move |event, window, cx| on_click(event, window, cx))
    });
    div()
        .flex()
        .flex_row()
        .h(px(face.height))
        .rounded(px(CORNER_RADIUS))
        .bg(plain.fill)
        .whitespace_nowrap()
        .text_size(px(face.text_size))
        .children(buttons)
}
