//! A small checkbox, which over several items can be neither on nor off.

use gpui::{Div, ElementId, Hsla, Role, SharedString, Stateful, Toggled, div, prelude::*, px, svg};

use crate::icons::Icon;

const SIDE: f32 = 12.0;
const CORNER_RADIUS: f32 = 3.0;
const BORDER_WIDTH: f32 = 1.0;
const CHECKMARK_SIDE: f32 = 9.0;
const DASH_WIDTH: f32 = 6.0;
const DASH_HEIGHT: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckBoxState {
    Unchecked,
    Checked,
    /// Some of the items under it are checked.
    Mixed,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CheckBoxColors {
    pub(crate) fill: Hsla,
    pub(crate) border: Hsla,
    pub(crate) checked_fill: Hsla,
    pub(crate) mark: Hsla,
}

/// At the end of a square of `target_side`, all of which takes the click. The
/// caller's handler changes the state; this only draws it.
pub(crate) fn check_box(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: CheckBoxState,
    target_side: f32,
    colors: CheckBoxColors,
) -> Stateful<Div> {
    let mark = match state {
        CheckBoxState::Unchecked => None,
        CheckBoxState::Checked => Some(
            svg()
                .path(Icon::Checkmark.path())
                .size(px(CHECKMARK_SIDE))
                .text_color(colors.mark)
                .into_any_element(),
        ),
        CheckBoxState::Mixed => Some(
            div()
                .w(px(DASH_WIDTH))
                .h(px(DASH_HEIGHT))
                .rounded_full()
                .bg(colors.mark)
                .into_any_element(),
        ),
    };
    let is_filled = mark.is_some();
    let drawn = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(SIDE))
        .rounded(px(CORNER_RADIUS))
        .when(is_filled, |it| it.bg(colors.checked_fill))
        .when(!is_filled, |it| {
            it.bg(colors.fill)
                .border(px(BORDER_WIDTH))
                .border_color(colors.border)
        })
        .children(mark);
    div()
        .id(id)
        .role(Role::CheckBox)
        .aria_label(label.into())
        .aria_toggled(match state {
            CheckBoxState::Unchecked => Toggled::False,
            CheckBoxState::Checked => Toggled::True,
            CheckBoxState::Mixed => Toggled::Mixed,
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .size(px(target_side))
        .child(drawn)
}
