//! A box naming the chosen value, after its image where it has one, with a chevron saying a list
//! opens from it. The caller opens its menu on click and draws it under the box.

use gpui::{
    AnyElement, Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px, svg,
};

use crate::components::keyboard_control::KeyboardControl;
use crate::icons::Icon;
use crate::sized_text::SizedText;

const SIDE_PADDING: f32 = 8.0;
const VERTICAL_PADDING: f32 = 2.0;
const ICON_GAP: f32 = 8.0;
const CHEVRON_GAP: f32 = 4.0;
const CORNER_RADIUS: f32 = 5.0;
const CHEVRON_SIZE: f32 = 9.0;

#[derive(Clone, Copy, Debug)]
pub struct PopUpButtonColors {
    pub fill: Hsla,
    pub text: Hsla,
}

/// What it takes to show its value whole, after an image `icon_width` wide.
pub fn pop_up_button_width(value_width: f32, icon_width: f32) -> f32 {
    let gaps_and_paddings = SIDE_PADDING * 2.0 + ICON_GAP + CHEVRON_GAP;
    value_width + icon_width + CHEVRON_SIZE + gaps_and_paddings
}

pub fn pop_up_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: impl Into<SharedString>,
    icon: Option<AnyElement>,
    colors: PopUpButtonColors,
    text_size: f32,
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
        .px(px(SIDE_PADDING))
        .py(px(VERTICAL_PADDING))
        .sized_text(text_size)
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_color(colors.text)
        .children(icon.map(|icon| div().flex_none().mr(px(ICON_GAP)).child(icon)))
        .child(div().flex_1().min_w_0().truncate().child(chosen))
        .child(
            svg()
                .flex_none()
                .path(Icon::ChevronDown.path())
                .ml(px(CHEVRON_GAP))
                .size(px(CHEVRON_SIZE))
                .text_color(colors.text),
        )
        .reached_by_tab_alone(CORNER_RADIUS)
}
