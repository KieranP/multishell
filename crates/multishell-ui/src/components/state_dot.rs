//! A small mark for a state in its colour: a dot, square, ring, ring around a dot
//! or arc orbiting a faint ring. See docs/design/agents/board-and-pane-rows.md.

use std::time::Duration;

use gpui::{AnyElement, Hsla, IntoElement, Transformation, div, prelude::*, px, svg};
use multishell_platform::{GlyphMotion, GlyphStroke};

use super::moving_glyph::MovingGlyph;
use crate::state_dot_rings::{ARC_SHARE, arc_path, ring_path};

/// The orbit's arc takes this long to go round once.
const ORBIT_PERIOD: Duration = Duration::from_millis(1100);
/// Waiting's ring fades this far and back, 0.9 s each way.
const PULSE_PERIOD: Duration = Duration::from_millis(1800);
const PULSE_FAINTEST_OPACITY: f32 = 0.3;
/// Faint enough that the arc on the track reads as what moves.
const ORBIT_TRACK_OPACITY: f32 = 0.3;
/// A square of the dot's full side weighs more than a circle beside it.
const SQUARE_SIDE_SHARE: f32 = 0.86;
const SQUARE_CORNER_SHARE: f32 = 0.18;
/// Waiting's centre dot.
const RING_CENTRE_SHARE: f32 = 0.36;
const RING_LINE: RingLine = RingLine {
    share: 0.18,
    thinnest: 1.2,
};
/// Heavier than the ring's, as the arc covers a fifth of its circle.
const ORBIT_LINE: RingLine = RingLine {
    share: 0.24,
    thinnest: 1.6,
};

/// A line that thins with its dot, down to where it would read as a hairline.
struct RingLine {
    share: f32,
    thinnest: f32,
}

impl RingLine {
    fn share_of(&self, diameter: f32) -> f32 {
        self.share.max(self.thinnest / diameter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateDotKind {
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

/// Inside the dot's edge.
fn stroke(arcs: &'static [(f32, f32)], width: f32) -> GlyphStroke {
    GlyphStroke {
        arcs,
        radius: (1.0 - width) / 2.0,
        width,
    }
}

/// `diameter` across, its shape centred in that square. One of each kind to an element with an
/// id, which a moving one is known by.
pub fn state_dot(kind: StateDotKind, color: Hsla, diameter: f32) -> AnyElement {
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
            .border(px(diameter * RING_LINE.share_of(diameter)))
            .border_color(color)
            .into_any_element(),
        StateDotKind::RingAroundDot => {
            let centre = diameter * RING_CENTRE_SHARE;
            let share = RING_LINE.share_of(diameter);
            let ring = MovingGlyph::new(
                "waiting-ring",
                ring_path(share),
                stroke(&[(0.0, 1.0)], share),
                GlyphMotion::Fading {
                    period: PULSE_PERIOD,
                    faintest: PULSE_FAINTEST_OPACITY,
                },
                color,
                diameter,
            );
            frame
                .relative()
                .child(div().absolute().child(ring))
                .child(div().size(px(centre)).rounded_full().bg(color))
                .into_any_element()
        }
        StateDotKind::OrbitingArc | StateDotKind::StillArc => {
            let share = ORBIT_LINE.share_of(diameter);
            let layer = |path| {
                svg()
                    .path(path)
                    .absolute()
                    .size(px(diameter))
                    .text_color(color)
            };
            let track = layer(ring_path(share))
                .with_transformation(Transformation::alpha(ORBIT_TRACK_OPACITY));
            let arc = if kind == StateDotKind::OrbitingArc {
                let arc = MovingGlyph::new(
                    "working-arc",
                    arc_path(share),
                    stroke(&[(0.0, ARC_SHARE)], share),
                    GlyphMotion::Turning {
                        period: ORBIT_PERIOD,
                    },
                    color,
                    diameter,
                );
                div().absolute().child(arc).into_any_element()
            } else {
                layer(arc_path(share)).into_any_element()
            };
            frame.relative().child(track).child(arc).into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_dots_lines_stop_thinning_and_a_larger_ones_keep_their_share() {
        let tenths = |line: RingLine, diameter| (line.share_of(diameter) * diameter * 10.0).round();
        assert_eq!(
            [tenths(RING_LINE, 6.0), tenths(RING_LINE, 10.0)],
            [12.0, 18.0]
        );
        assert_eq!(
            [tenths(ORBIT_LINE, 6.0), tenths(ORBIT_LINE, 10.0)],
            [16.0, 24.0]
        );
    }
}
