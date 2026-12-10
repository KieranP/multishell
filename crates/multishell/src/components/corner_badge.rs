//! A badge on a glyph's lower right corner, ringed in what it sits on so it
//! reads as a gap rather than a second ring of colour. See
//! Docs/design/agents/board-and-pane-rows.md.

use gpui::{AnyElement, Hsla, IntoElement, div, prelude::*, px};

/// Below this a badge's shape stops reading.
const LEAST_BADGE_SIZE: f32 = 7.0;
const BADGE_SHARE_OF_GLYPH: f32 = 0.6;
const RING_WIDTH: f32 = 1.2;
/// How far past the glyph's corner the badge sits, as shares of the glyph, so
/// what it covers is the mark's edge rather than its middle.
const OFFSET_SHARES: (f32, f32) = (0.26, 0.2);

/// Where a badge on a glyph `glyph_size` tall draws, under the theme's scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CornerBadgeLayout {
    /// The badge's own size, scaled.
    pub(crate) diameter: f32,
    /// Its ring's outer size.
    pub(crate) ring_diameter: f32,
    /// How far the ring's right and bottom edges reach past the glyph's.
    pub(crate) overhang_right: f32,
    pub(crate) overhang_bottom: f32,
}

impl CornerBadgeLayout {
    /// A scaled badge grows about its centre, so it moves out by half its growth.
    pub(crate) fn on_glyph(glyph_size: f32, scale: f32) -> CornerBadgeLayout {
        let design = (glyph_size * BADGE_SHARE_OF_GLYPH)
            .round()
            .max(LEAST_BADGE_SIZE);
        let diameter = design * scale;
        let growth = (diameter - design) / 2.0;
        CornerBadgeLayout {
            diameter,
            ring_diameter: diameter + RING_WIDTH * 2.0,
            overhang_right: glyph_size * OFFSET_SHARES.0 + growth,
            overhang_bottom: glyph_size * OFFSET_SHARES.1 + growth,
        }
    }
}

/// `glyph` with `badge` on its corner, ringed in `ring` with `wash` over it.
/// The badge overhangs without taking room, as the glyph's layout ignores it.
pub(crate) fn with_corner_badge(
    glyph: impl IntoElement,
    badge: Option<AnyElement>,
    layout: CornerBadgeLayout,
    ring: Hsla,
    wash: Option<Hsla>,
) -> impl IntoElement {
    let ring_div = |fill: Hsla| div().absolute().inset_0().rounded_full().bg(fill);
    div()
        .relative()
        .flex_none()
        .child(glyph)
        .when_some(badge, |glyph, badge| {
            glyph.child(
                div()
                    .absolute()
                    .right(px(-layout.overhang_right))
                    .bottom(px(-layout.overhang_bottom))
                    .size(px(layout.ring_diameter))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ring_div(ring))
                    .when_some(wash, |ringed, wash| ringed.child(ring_div(wash)))
                    .child(badge),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_badge_is_six_tenths_of_its_glyph_in_whole_points_and_never_below_seven() {
        assert_eq!(CornerBadgeLayout::on_glyph(15.0, 1.0).diameter, 9.0);
        assert_eq!(CornerBadgeLayout::on_glyph(14.0, 1.0).diameter, 8.0);
        assert_eq!(CornerBadgeLayout::on_glyph(10.0, 1.0).diameter, 7.0);
    }

    #[test]
    fn the_ring_adds_its_width_on_each_side() {
        let layout = CornerBadgeLayout::on_glyph(15.0, 1.0);
        assert!((layout.ring_diameter - 11.4).abs() < 1e-4);
    }

    #[test]
    fn an_unscaled_badge_overhangs_by_its_glyphs_shares() {
        let layout = CornerBadgeLayout::on_glyph(15.0, 1.0);
        assert!((layout.overhang_right - 3.9).abs() < 1e-4);
        assert!((layout.overhang_bottom - 3.0).abs() < 1e-4);
    }

    #[test]
    fn a_scaled_badge_keeps_its_centre_by_moving_out_half_its_growth() {
        let unscaled = CornerBadgeLayout::on_glyph(15.0, 1.0);
        let scaled = CornerBadgeLayout::on_glyph(15.0, 1.4);
        let growth = (scaled.diameter - unscaled.diameter) / 2.0;
        assert!((scaled.diameter - 12.6).abs() < 1e-4);
        assert!((scaled.overhang_right - unscaled.overhang_right - growth).abs() < 1e-4);
        assert!((scaled.overhang_bottom - unscaled.overhang_bottom - growth).abs() < 1e-4);
    }
}
