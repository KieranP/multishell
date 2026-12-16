//! A box naming the chosen value, after its image where it has one, with a
//! chevron saying a list opens from it. The caller opens its menu on click
//! and draws it under the box.

use gpui::{
    AnyElement, Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px, svg,
};

use crate::icons::Icon;
use crate::metrics::HAIRLINE_THICKNESS;

const HEIGHT: f32 = 24.0;
const SIDE_PADDING: f32 = 6.0;
const CORNER_RADIUS: f32 = 5.0;
const CHEVRON_SIZE: f32 = 9.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PopUpButtonColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
    pub(crate) chevron: Hsla,
}

/// What it takes to show its value whole, after an image `icon_width` wide.
pub(crate) fn pop_up_button_width(value_width: f32, icon_width: f32) -> f32 {
    let gaps_and_paddings = SIDE_PADDING * 4.0 + HAIRLINE_THICKNESS * 2.0;
    value_width + icon_width + CHEVRON_SIZE + gaps_and_paddings
}

pub(crate) fn pop_up_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: impl Into<SharedString>,
    icon: Option<AnyElement>,
    colors: PopUpButtonColors,
) -> Stateful<Div> {
    let (label, chosen) = (label.into(), chosen.into());
    div()
        .id(id)
        .role(Role::ComboBox)
        .aria_label(label)
        .aria_value(chosen.clone())
        .relative()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDE_PADDING))
        .h(px(HEIGHT))
        .px(px(SIDE_PADDING))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.background)
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.border)
        .text_color(colors.text)
        .children(icon)
        .child(div().flex_1().min_w_0().truncate().child(chosen))
        .child(
            svg()
                .flex_none()
                .path(Icon::MenuChevron.path())
                .size(px(CHEVRON_SIZE))
                .text_color(colors.chevron),
        )
}
