//! A checkbox drawn as AppKit's is, which over several items can be neither on
//! nor off. Its sizes and colours were measured from AppKit's own.

use gpui::{
    Div, ElementId, Hsla, Role, SharedString, Stateful, Toggled, div, prelude::*, px, svg, white,
};

use crate::components::keyboard_control::KeyboardControl;
use crate::components::system_colors::{ink, system_accent};
use crate::icons::Icon;

const SIDE: f32 = 16.0;
const CORNER_RADIUS: f32 = 5.0;
const DASH_WIDTH: f32 = 6.0;
const DASH_HEIGHT: f32 = 2.0;
const UNCHECKED_FILL_OPACITY: f32 = 0.1;
const INACTIVE_FILL_OPACITY: f32 = 0.14;
const INACTIVE_MARK_OPACITY: f32 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckBoxState {
    Unchecked,
    Checked,
    /// Some of the items under it are checked.
    Mixed,
}

/// What the box's look follows besides its state.
#[derive(Clone, Copy, Debug)]
pub struct CheckBoxGround {
    pub is_dark: bool,
    pub is_window_active: bool,
}

struct CheckBoxColors {
    fill: Hsla,
    mark: Hsla,
}

/// In the accent colour only in the window with the keyboard, as AppKit draws one.
fn check_box_colors(state: CheckBoxState, ground: CheckBoxGround) -> CheckBoxColors {
    let ink = ink(ground.is_dark);
    let (fill, mark) = match (state, ground.is_window_active) {
        (CheckBoxState::Unchecked, _) => (ink.opacity(UNCHECKED_FILL_OPACITY), ink),
        (_, true) => (system_accent(ground.is_dark), white()),
        (_, false) => (
            ink.opacity(INACTIVE_FILL_OPACITY),
            ink.opacity(INACTIVE_MARK_OPACITY),
        ),
    };
    CheckBoxColors { fill, mark }
}

/// At the end of a square of `target_side`, all of which takes the click. The
/// caller's handler changes the state; this only draws it.
pub fn check_box(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: CheckBoxState,
    target_side: f32,
    ground: CheckBoxGround,
) -> Stateful<Div> {
    let colors = check_box_colors(state, ground);
    let mark = match state {
        CheckBoxState::Unchecked => None,
        CheckBoxState::Checked => Some(
            svg()
                .path(Icon::CheckBoxTick.path())
                .size(px(SIDE))
                .text_color(colors.mark)
                .into_any_element(),
        ),
        CheckBoxState::Mixed => Some(
            div()
                .w(px(DASH_WIDTH))
                .h(px(DASH_HEIGHT))
                .bg(colors.mark)
                .into_any_element(),
        ),
    };
    let drawn = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(SIDE))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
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
        .reached_by_tab_alone(CORNER_RADIUS)
}

#[cfg(test)]
mod tests {
    use gpui::black;

    use super::*;

    const ACTIVE_DARK: CheckBoxGround = CheckBoxGround {
        is_dark: true,
        is_window_active: true,
    };

    #[test]
    fn a_checked_or_mixed_box_is_filled_with_the_accent_only_in_the_active_window() {
        for state in [CheckBoxState::Checked, CheckBoxState::Mixed] {
            let colors = check_box_colors(state, ACTIVE_DARK);
            assert_eq!(colors.fill, system_accent(true));
            assert_eq!(colors.mark, white());
            let inactive = CheckBoxGround {
                is_window_active: false,
                ..ACTIVE_DARK
            };
            assert_eq!(
                check_box_colors(state, inactive).fill,
                white().opacity(0.14)
            );
        }
    }

    #[test]
    fn an_unchecked_box_looks_the_same_in_either_window_and_darkens_a_light_theme() {
        for is_window_active in [true, false] {
            let light = CheckBoxGround {
                is_dark: false,
                is_window_active,
            };
            let colors = check_box_colors(CheckBoxState::Unchecked, light);
            assert_eq!(colors.fill, black().opacity(0.1));
        }
    }
}
