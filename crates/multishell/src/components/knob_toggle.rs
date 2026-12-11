//! A small switch whose knob slides to the on side, alone or after a label.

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

/// The track and its knob, `width` by `height`, drawn on or off.
pub(crate) fn knob_track(is_on: bool, width: f32, height: f32, colors: KnobToggleColors) -> Div {
    let knob = div()
        .size(px(height - 2.0 * KNOB_INSET))
        .rounded_full()
        .bg(colors.knob);
    div()
        .flex_none()
        .flex()
        .items_center()
        .px(px(KNOB_INSET))
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .when(is_on, |track| track.justify_end())
        .bg(if is_on {
            colors.track_on
        } else {
            colors.track_off
        })
        .child(knob)
}

/// The switch alone, named for a screen reader by `label`. The caller's click
/// handler flips the setting; this only draws it.
pub(crate) fn knob_switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    (width, height): (f32, f32),
    colors: KnobToggleColors,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label.into())
        .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
        .cursor_pointer()
        .child(knob_track(is_on, width, height, colors))
}

/// The caller's click handler flips the setting; this only draws it.
pub(crate) fn knob_toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    label_size: f32,
    colors: KnobToggleColors,
) -> Stateful<Div> {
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
        .child(knob_track(is_on, TRACK_WIDTH, TRACK_HEIGHT, colors))
}
