//! A small switch whose knob slides to the on side, alone or after a label.

use gpui::{
    BoxShadow, Div, ElementId, Hsla, Role, SharedString, Stateful, Toggled, black, div, point,
    prelude::*, px,
};

use crate::components::keyboard_control::KeyboardControl;
use crate::metrics::GLYPH_BUTTON_CORNER_RADIUS;

const TOGGLE_FACE: SwitchFace = SwitchFace {
    track_width: 26.0,
    track_height: 15.0,
    knob_width: 11.0,
    knob_inset: 2.0,
    has_knob_shadow: false,
};
const LABEL_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct KnobToggleColors {
    pub track_on: Hsla,
    pub track_off: Hsla,
    pub knob: Hsla,
}

/// How large a switch's track and knob are, the knob's height the track's less
/// the insets above and below it.
#[derive(Clone, Copy, Debug)]
pub struct SwitchFace {
    pub track_width: f32,
    pub track_height: f32,
    pub knob_width: f32,
    pub knob_inset: f32,
    pub has_knob_shadow: bool,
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
pub fn knob_switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    face: SwitchFace,
    colors: KnobToggleColors,
) -> Stateful<Div> {
    undrawn_switch(id, label.into(), is_on).child(knob_track(is_on, face, colors))
}

/// What it is and says, for a switch to draw.
fn undrawn_switch(id: impl Into<ElementId>, label: SharedString, is_on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(Toggled::from(is_on))
}

/// The caller's click handler flips the setting; this only draws it.
pub fn knob_toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    label_size: f32,
    label_color: Hsla,
    colors: KnobToggleColors,
) -> Stateful<Div> {
    let label = label.into();
    undrawn_switch(id, label.clone(), is_on)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_GAP))
        .text_size(px(label_size))
        .text_color(label_color)
        .whitespace_nowrap()
        .child(label)
        .child(knob_track(is_on, TOGGLE_FACE, colors))
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
}
