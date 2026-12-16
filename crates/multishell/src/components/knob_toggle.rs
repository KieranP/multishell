//! A small switch whose knob slides to the on side, alone or after a label.

use gpui::{
    BoxShadow, Div, ElementId, Hsla, Role, SharedString, Stateful, Toggled, black, div, point,
    prelude::*, px,
};

const TOGGLE_FACE: SwitchFace = SwitchFace {
    track_width: 26.0,
    track_height: 15.0,
    knob_width: 11.0,
    knob_inset: 2.0,
    has_knob_shadow: false,
};
const LABEL_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct KnobToggleColors {
    pub(crate) label: Hsla,
    pub(crate) track_on: Hsla,
    pub(crate) track_off: Hsla,
    pub(crate) knob: Hsla,
}

/// How large a switch's track and knob are, the knob's height the track's less
/// the insets above and below it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SwitchFace {
    pub(crate) track_width: f32,
    pub(crate) track_height: f32,
    pub(crate) knob_width: f32,
    pub(crate) knob_inset: f32,
    pub(crate) has_knob_shadow: bool,
}

/// Measured of AppKit's switch.
fn knob_shadow() -> BoxShadow {
    BoxShadow {
        color: black().opacity(0.08),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(1.6),
        spread_radius: px(0.0),
        inset: false,
    }
}

/// The track and its knob, drawn on or off.
fn knob_track(is_on: bool, face: SwitchFace, colors: KnobToggleColors) -> Div {
    let knob = div()
        .w(px(face.knob_width))
        .h(px(face.track_height - 2.0 * face.knob_inset))
        .rounded_full()
        .when(face.has_knob_shadow, |knob| {
            knob.shadow(vec![knob_shadow()])
        })
        .bg(colors.knob);
    div()
        .flex_none()
        .flex()
        .items_center()
        .px(px(face.knob_inset))
        .w(px(face.track_width))
        .h(px(face.track_height))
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
    face: SwitchFace,
    colors: KnobToggleColors,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label.into())
        .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
        .cursor_pointer()
        .child(knob_track(is_on, face, colors))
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
        .child(knob_track(is_on, TOGGLE_FACE, colors))
}
