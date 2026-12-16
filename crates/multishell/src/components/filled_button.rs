//! A text button on a fill of its own, hugging its words, as a review card's, a
//! send foot's and an All changes notice's are.

use gpui::{Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px, relative};

use crate::components::screen_reader::DisabledControl;
use crate::metrics::TEXT_LINE_HEIGHT;

const SIDE_PADDING: f32 = 8.0;
const VERTICAL_PADDING: f32 = 2.0;
const CORNER_RADIUS: f32 = 5.0;
const DISABLED_OPACITY: f32 = 0.4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct FilledButtonColors {
    pub(crate) fill: Hsla,
    pub(crate) text: Hsla,
}

/// Its id finds it in a test too. One disabled is dimmed, and the caller gives
/// it no click.
pub(crate) fn filled_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    colors: FilledButtonColors,
    text_size: f32,
    is_disabled: bool,
) -> Stateful<Div> {
    let (id, label) = (id.into(), label.into());
    div()
        .id(ElementId::from(id.clone()))
        .debug_selector(move || id.to_string())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .px(px(SIDE_PADDING))
        .py(px(VERTICAL_PADDING))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .whitespace_nowrap()
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_size(px(text_size))
        .text_color(colors.text)
        .when(is_disabled, |button| {
            button.opacity(DISABLED_OPACITY).reads_as_disabled()
        })
        .child(label)
}

pub(crate) fn filled_button_width(label_width: f32) -> f32 {
    label_width + SIDE_PADDING * 2.0
}
