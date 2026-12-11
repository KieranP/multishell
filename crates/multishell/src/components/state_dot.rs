//! A small mark for a state, in its colour: a filled dot, a square, a ring,
//! a ring around a dot, or an arc orbiting a faint ring. See
//! Docs/design/agents/board-and-pane-rows.md.

use std::time::Duration;

use gpui::{
    AnyElement, Easing, Hsla, IntoElement, TimedTransformation, Transformation, div, prelude::*,
    px, svg,
};

use crate::icons::Icon;

/// The orbit's arc takes this long to go round once.
const ORBIT_PERIOD: Duration = Duration::from_millis(1100);
/// Waiting's ring fades this far and back, 0.9 s each way, as Swift's did.
const PULSE_PERIOD: Duration = Duration::from_millis(1800);
const PULSE_FAINTEST_OPACITY: f32 = 0.3;
/// Faint enough that the arc on the track reads as what moves.
const ORBIT_TRACK_OPACITY: f32 = 0.3;
/// A square of the dot's full side weighs more than a circle beside it.
const SQUARE_SIDE_SHARE: f32 = 0.86;
const SQUARE_CORNER_SHARE: f32 = 0.18;
/// Waiting's centre dot and ring, as Swift's StateDot drew them.
const RING_CENTRE_SHARE: f32 = 0.36;
const RING_STROKE_SHARE: f32 = 0.18;
const THINNEST_RING_STROKE: f32 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StateDotKind {
    Filled,
    Square,
    /// Hollow, for nothing to report.
    Ring,
    /// Waiting for the user: the ring pulses, held still under Reduce Motion.
    RingAroundDot,
    /// Moves, for a state that is ongoing.
    OrbitingArc,
    /// The orbit held still, where nothing is under way to move it.
    StillArc,
}

/// `diameter` across, its shape centred in that square.
pub(crate) fn state_dot(kind: StateDotKind, color: Hsla, diameter: f32) -> AnyElement {
    let frame = div()
        .flex_none()
        .size(px(diameter))
        .flex()
        .items_center()
        .justify_center();
    match kind {
        StateDotKind::Filled => frame.rounded_full().bg(color).into_any_element(),
        StateDotKind::Square => {
            let side = diameter * SQUARE_SIDE_SHARE;
            frame
                .child(
                    div()
                        .size(px(side))
                        .rounded(px(side * SQUARE_CORNER_SHARE))
                        .bg(color),
                )
                .into_any_element()
        }
        StateDotKind::Ring => frame
            .rounded_full()
            .border(px((diameter * RING_STROKE_SHARE).max(THINNEST_RING_STROKE)))
            .border_color(color)
            .into_any_element(),
        StateDotKind::RingAroundDot => {
            let centre = diameter * RING_CENTRE_SHARE;
            // An svg, the one element GPUI animates on its own clock.
            let ring = svg()
                .path(Icon::WaitingRing.path())
                .absolute()
                .size(px(diameter))
                .text_color(color)
                .with_timed_transformation(
                    TimedTransformation::new(PULSE_PERIOD)
                        .to(Transformation::alpha(PULSE_FAINTEST_OPACITY))
                        .with_alpha_easing(Easing::EaseInOut)
                        .alternate(),
                );
            frame
                .relative()
                .child(ring)
                .child(div().size(px(centre)).rounded_full().bg(color))
                .into_any_element()
        }
        StateDotKind::OrbitingArc | StateDotKind::StillArc => {
            // The icons' stroke is 0.24 of their box, Swift's weight for any dot of 7 pt or more.
            let layer = |icon: Icon| {
                svg()
                    .path(icon.path())
                    .absolute()
                    .size(px(diameter))
                    .text_color(color)
            };
            let track = layer(Icon::OrbitTrack)
                .with_transformation(Transformation::alpha(ORBIT_TRACK_OPACITY));
            let arc = layer(Icon::OrbitArc);
            let arc = if kind == StateDotKind::OrbitingArc {
                arc.with_timed_transformation(TimedTransformation::rotation(
                    ORBIT_PERIOD,
                    Transformation::default(),
                ))
                .into_any_element()
            } else {
                arc.into_any_element()
            };
            frame.relative().child(track).child(arc).into_any_element()
        }
    }
}
