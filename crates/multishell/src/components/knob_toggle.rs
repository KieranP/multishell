//! A label beside a small switch whose knob slides to the on side.

use gpui::{Div, ElementId, Hsla, Role, SharedString, Stateful, Toggled, div, prelude::*, px};

const TRACK_WIDTH: f32 = 26.0;
const TRACK_HEIGHT: f32 = 15.0;
const KNOB_INSET: f32 = 2.0;
const LABEL_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct KnobToggleColors {
    pub(crate) label: Hsla,
    pub(crate) track_on: Hsla,
    pub(crate) track_off: Hsla,
    pub(crate) knob: Hsla,
}

/// The caller's click handler flips the setting; this only draws it.
pub(crate) fn knob_toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    label_size: f32,
    colors: KnobToggleColors,
) -> Stateful<Div> {
    let knob = div()
        .size(px(TRACK_HEIGHT - 2.0 * KNOB_INSET))
        .rounded_full()
        .bg(colors.knob);
    let track = div()
        .flex_none()
        .flex()
        .items_center()
        .px(px(KNOB_INSET))
        .w(px(TRACK_WIDTH))
        .h(px(TRACK_HEIGHT))
        .rounded_full()
        .when(is_on, |track| track.justify_end())
        .bg(if is_on {
            colors.track_on
        } else {
            colors.track_off
        })
        .child(knob);
    let label = label.into();
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label.clone())
        .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_GAP))
        .cursor_pointer()
        .text_size(px(label_size))
        .text_color(colors.label)
        .whitespace_nowrap()
        .child(label)
        .child(track)
}
