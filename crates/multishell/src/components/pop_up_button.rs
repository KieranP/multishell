//! A box naming the chosen value, after its image where it has one, with a
//! chevron saying a list opens from it. The caller opens its menu on click
//! and draws it under the box.

use gpui::{
    AnyElement, Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px, relative,
    svg,
};

use crate::icons::Icon;
use crate::metrics::TEXT_LINE_HEIGHT;

const SIDE_PADDING: f32 = 8.0;
const VERTICAL_PADDING: f32 = 2.0;
const ICON_GAP: f32 = 8.0;
const CHEVRON_GAP: f32 = 4.0;
const CORNER_RADIUS: f32 = 5.0;
const CHEVRON_SIZE: f32 = 10.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PopUpButtonColors {
    pub(crate) fill: Hsla,
    pub(crate) text: Hsla,
}

/// What it takes to show its value whole, after an image `icon_width` wide.
pub(crate) fn pop_up_button_width(value_width: f32, icon_width: f32) -> f32 {
    let gaps_and_paddings = SIDE_PADDING * 2.0 + ICON_GAP + CHEVRON_GAP;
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
        .px(px(SIDE_PADDING))
        .py(px(VERTICAL_PADDING))
        .line_height(relative(TEXT_LINE_HEIGHT))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_color(colors.text)
        .children(icon.map(|icon| div().flex_none().mr(px(ICON_GAP)).child(icon)))
        .child(div().flex_1().min_w_0().truncate().child(chosen))
        .child(
            svg()
                .flex_none()
                .path(Icon::MenuChevron.path())
                .ml(px(CHEVRON_GAP))
                .size(px(CHEVRON_SIZE))
                .text_color(colors.text),
        )
}
