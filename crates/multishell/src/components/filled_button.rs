//! A text button on a fill of its own, as a review card's and a send foot's are.

use gpui::{Div, Hsla, Role, SharedString, Stateful, div, prelude::*, px};

const HEIGHT: f32 = 24.0;
const SIDE_PADDING: f32 = 10.0;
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
    id: &'static str,
    label: impl Into<SharedString>,
    colors: FilledButtonColors,
    text_size: f32,
    is_disabled: bool,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .h(px(HEIGHT))
        .px(px(SIDE_PADDING))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_size(px(text_size))
        .text_color(colors.text)
        .when(is_disabled, |button| {
            button
                .opacity(DISABLED_OPACITY)
                .a11y_synthetic_children(|it| it.parent_node().set_disabled())
        })
        .child(label)
}

pub(crate) fn filled_button_width(label_width: f32) -> f32 {
    label_width + SIDE_PADDING * 2.0
}
