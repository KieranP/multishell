//! How a symbol is sized and placed over its cells, by the rules of Ghostty's
//! `RenderOptions.Constraint`. Lengths are device pixels, and up is up.

use crate::config::{MetricAdjustments, adjusted_length};
use crate::grid_geometry::CellMetrics;

/// The space a glyph's outline takes, from the bottom left of its first cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GlyphBox {
    pub(super) left: f64,
    pub(super) bottom: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

/// The cell, and within it the box the pane's font asks for before rounding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SymbolMetrics {
    /// Device pixels in a point.
    pub(crate) scale: f64,
    pub(crate) em: f64,
    pub(crate) cell_width: f64,
    pub(crate) cell_height: f64,
    /// From the cell's bottom, as the two below are.
    pub(crate) baseline: f64,
    pub(crate) face_bottom: f64,
    pub(crate) face_height: f64,
    pub(crate) face_width: f64,
    pub(crate) glyph_inset: f64,
    pub(crate) icon_height: f64,
    pub(crate) icon_height_in_one_cell: f64,
}

impl SymbolMetrics {
    /// For a font of `em` device pixels whose capitals are `cap_height` tall.
    pub(crate) fn new(
        cell: CellMetrics,
        em: f32,
        cap_height: f32,
        adjustments: &MetricAdjustments,
    ) -> SymbolMetrics {
        let face = cell.face_box;
        let icon_height = |height| adjusted_length(f64::from(height), adjustments.icon_height);
        SymbolMetrics {
            scale: f64::from(cell.pixels(1.0)),
            em: f64::from(em),
            cell_width: f64::from(cell.width_pixels()),
            cell_height: f64::from(cell.height_pixels()),
            baseline: f64::from(cell.pixels(cell.height - cell.baseline)),
            face_bottom: f64::from(face.bottom),
            face_height: f64::from(face.height),
            face_width: f64::from(face.width),
            glyph_inset: f64::from(cell.pixels(cell.glyph_inset)),
            icon_height: icon_height(face.height),
            icon_height_in_one_cell: icon_height((2.0 * cap_height + face.height) / 3.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sizing {
    /// Shrunk where it is too big.
    Fit,
    /// Shrunk or grown to touch the sides.
    Cover,
    /// Shrunk where it is too big, and grown to no more than one cell.
    FitOrCoverOneCell,
    /// Each way by itself, over the whole cell.
    Stretch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// Where the font has it, moved in by as much as it sticks out.
    Kept,
    /// The left or the bottom.
    Start,
    /// The right or the top.
    End,
    /// The middle, across that of the first cell alone.
    Middle,
    MiddleOfAllCells,
}

/// The part of its group's box a glyph takes: one of a set drawn to match is
/// scaled as the whole set is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GroupShare {
    width: f64,
    height: f64,
    left: f64,
    bottom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FitRule {
    sizing: Sizing,
    across: Place,
    up: Place,
    /// Left clear above and below, and at each side, in heights and widths of
    /// the font's cell. Less than nothing overlaps the neighbour.
    clear_ends: f64,
    clear_sides: f64,
    group_share: GroupShare,
    greatest_width_to_height: Option<f64>,
    most_cells: u8,
    is_icon_tall: bool,
}

impl FitRule {
    /// For a symbol no other rule is for.
    pub(super) const FIT: FitRule = FitRule {
        sizing: Sizing::Fit,
        across: Place::Kept,
        up: Place::Kept,
        clear_ends: 0.0,
        clear_sides: 0.0,
        group_share: GroupShare {
            width: 1.0,
            height: 1.0,
            left: 0.0,
            bottom: 0.0,
        },
        greatest_width_to_height: None,
        most_cells: 2,
        is_icon_tall: false,
    };

    pub(super) const COVER: FitRule = FitRule {
        sizing: Sizing::Cover,
        across: Place::Middle,
        up: Place::Middle,
        ..FitRule::FIT
    };

    pub(super) const ICON: FitRule = FitRule {
        sizing: Sizing::FitOrCoverOneCell,
        is_icon_tall: true,
        ..FitRule::COVER
    };

    pub(super) const EMOJI: FitRule = FitRule {
        across: Place::MiddleOfAllCells,
        clear_sides: 0.025,
        ..FitRule::COVER
    };

    pub(super) const STRETCH: FitRule = FitRule {
        sizing: Sizing::Stretch,
        ..FitRule::COVER
    };

    pub(super) const fn against_the_left(mut self) -> FitRule {
        self.across = Place::Start;
        self
    }

    pub(super) const fn against_the_right(mut self) -> FitRule {
        self.across = Place::End;
        self
    }

    pub(super) const fn at_its_own_level(mut self) -> FitRule {
        self.up = Place::Kept;
        self
    }

    pub(super) const fn in_one_cell(mut self) -> FitRule {
        self.most_cells = 1;
        self
    }

    pub(super) const fn as_tall_as_text(mut self) -> FitRule {
        self.is_icon_tall = false;
        self
    }

    pub(super) const fn as_tall_as_icons(mut self) -> FitRule {
        self.is_icon_tall = true;
        self
    }

    pub(super) const fn no_wider_than(mut self, heights: f64) -> FitRule {
        self.greatest_width_to_height = Some(heights);
        self
    }

    pub(super) const fn padded(mut self, ends: f64, sides: f64) -> FitRule {
        self.clear_ends = ends;
        self.clear_sides = sides;
        self
    }

    pub(super) const fn within(mut self, [width, height, left, bottom]: [f64; 4]) -> FitRule {
        self.group_share = GroupShare {
            width,
            height,
            left,
            bottom,
        };
        self
    }

    /// `glyph` as this rule has it drawn, `cells` being free for it.
    pub(super) fn fitted(self, glyph: GlyphBox, metrics: &SymbolMetrics, cells: u8) -> GlyphBox {
        if self.sizing != Sizing::Stretch {
            let fitted = self.fitted_to_face(glyph, metrics, cells.min(self.most_cells));
            return GlyphBox {
                left: fitted.left + metrics.glyph_inset,
                ..fitted
            };
        }
        // As in Ghostty, a stretched shape has to meet the cells beside it, so
        // it goes by the grid and not the font, and needs no overlap.
        let grid = SymbolMetrics {
            face_width: metrics.cell_width,
            face_height: metrics.cell_height,
            face_bottom: 0.0,
            ..*metrics
        };
        let is_font_wide = metrics.cell_width > 0.9 * metrics.cell_height;
        let cells = if is_font_wide { 1 } else { cells };
        FitRule {
            clear_ends: self.clear_ends.max(0.0),
            clear_sides: self.clear_sides.max(0.0),
            ..self
        }
        .fitted_to_face(glyph, &grid, cells.min(self.most_cells))
    }

    fn fitted_to_face(self, glyph: GlyphBox, metrics: &SymbolMetrics, cells: u8) -> GlyphBox {
        let share = self.group_share;
        let (width, height) = (glyph.width / share.width, glyph.height / share.height);
        let group = GlyphBox {
            left: glyph.left - width * share.left,
            bottom: glyph.bottom - height * share.bottom,
            width,
            height,
        };
        let (across, up) = self.scale(group, metrics, cells);
        let scaled = GlyphBox {
            left: group.left + group.width * (1.0 - across) / 2.0,
            bottom: group.bottom + group.height * (1.0 - up) / 2.0,
            width: group.width * across,
            height: group.height * up,
        };
        GlyphBox {
            left: self.left_of(scaled, metrics, cells) + scaled.width * share.left,
            bottom: self.bottom_of(scaled, metrics) + scaled.height * share.bottom,
            width: glyph.width * across,
            height: glyph.height * up,
        }
    }

    fn scale(self, group: GlyphBox, metrics: &SymbolMetrics, cells: u8) -> (f64, f64) {
        let height = match (self.is_icon_tall, cells) {
            (false, _) => metrics.face_height,
            (true, 1) => metrics.icon_height_in_one_cell,
            (true, _) => metrics.icon_height,
        };
        let across = (f64::from(cells) - 2.0 * self.clear_sides) * metrics.face_width / group.width;
        let up = (1.0 - 2.0 * self.clear_ends) * height / group.height;
        let both = across.min(up);
        let (across, up) = match self.sizing {
            Sizing::Stretch => (across, up),
            Sizing::Cover => (both, both),
            Sizing::Fit => (both.min(1.0), both.min(1.0)),
            // A space after an icon never makes it smaller than it was in one.
            Sizing::FitOrCoverOneCell if cells > 1 && both > 1.0 => {
                let in_one_cell = self.scale(group, metrics, 1).1.max(1.0);
                (in_one_cell, in_one_cell)
            }
            Sizing::FitOrCoverOneCell => (both, both),
        };
        let widest = self
            .greatest_width_to_height
            .map_or(f64::INFINITY, |it| it * group.height * up / group.width);
        (across.min(widest), up)
    }

    fn bottom_of(self, group: GlyphBox, metrics: &SymbolMetrics) -> f64 {
        let clear = self.clear_ends * metrics.face_height;
        let lowest = metrics.face_bottom + clear;
        let highest = metrics.face_bottom + metrics.face_height - group.height - clear;
        let middle = (lowest + highest) / 2.0;
        match self.up {
            Place::Kept if highest < lowest => middle,
            Place::Kept => group.bottom.min(highest).max(lowest),
            Place::Start => lowest,
            Place::End => highest,
            Place::Middle | Place::MiddleOfAllCells => middle,
        }
    }

    /// Never past the left edge, where the character before it is.
    fn left_of(self, group: GlyphBox, metrics: &SymbolMetrics, cells: u8) -> f64 {
        let clear = self.clear_sides * metrics.face_width;
        let last_cell = f64::from(cells.saturating_sub(1)) * metrics.cell_width;
        let rightmost_in_one_cell = metrics.face_width - group.width - clear;
        let rightmost = last_cell + rightmost_in_one_cell;
        match self.across {
            Place::Kept => group.left.min(rightmost).max(clear),
            Place::Start => clear,
            Place::End => rightmost.max(clear),
            Place::Middle => ((clear + rightmost_in_one_cell) / 2.0).max(clear),
            Place::MiddleOfAllCells => ((clear + rightmost) / 2.0).max(clear),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::nerd_font_rules::nerd_font_rule;
    use super::*;

    /// Those of Ghostty's own tests, for JetBrains Mono at 16 pixels.
    const METRICS: SymbolMetrics = SymbolMetrics {
        scale: 1.0,
        em: 16.0,
        cell_width: 10.0,
        cell_height: 22.0,
        baseline: 5.0,
        face_bottom: 0.2,
        face_height: 21.12,
        face_width: 9.6,
        glyph_inset: 0.0,
        icon_height: 21.12,
        icon_height_in_one_cell: 44.48 / 3.0,
    };

    fn glyph(left: f64, bottom: f64, width: f64, height: f64) -> GlyphBox {
        GlyphBox {
            left,
            bottom,
            width,
            height,
        }
    }

    #[track_caller]
    fn assert_near(drawn: GlyphBox, expected: GlyphBox) {
        let is_near = [
            (drawn.left, expected.left),
            (drawn.bottom, expected.bottom),
            (drawn.width, expected.width),
            (drawn.height, expected.height),
        ]
        .iter()
        .all(|(drawn, expected)| (drawn - expected).abs() < 0.0001);
        assert!(is_near, "{drawn:?} is not {expected:?}");
    }

    #[test]
    fn a_symbol_too_wide_for_its_cell_is_shrunk_and_one_with_room_is_left_alone() {
        let square = glyph(2.864, 5.304, 10.272, 10.272);

        assert_near(
            FitRule::FIT.fitted(square, &METRICS, 1),
            glyph(0.0, 5.64, 9.6, 9.6),
        );
        assert_near(FitRule::FIT.fitted(square, &METRICS, 2), square);
    }

    #[test]
    fn an_icon_of_a_set_is_shrunk_as_the_set_is_and_keeps_its_size_with_room() {
        let rule = nerd_font_rule('\u{ea61}').unwrap();
        let light_bulb = glyph(3.015625, 3.76525, 9.015625, 13.015625);

        assert_near(
            rule.fitted(light_bulb, &METRICS, 1),
            glyph(0.8125, 5.950_695, 7.2125, 10.4125),
        );
        assert_near(
            rule.fitted(light_bulb, &METRICS, 2),
            glyph(1.015625, 4.748_369, 9.015625, 13.015625),
        );
    }

    #[test]
    fn a_shape_that_ends_a_bar_is_stretched_over_the_whole_of_its_cells() {
        let rule = nerd_font_rule('\u{e0c0}').unwrap();
        let flame = glyph(-0.796875, 1.7109375, 16.796875, 16.46875);

        assert_near(rule.fitted(flame, &METRICS, 1), glyph(0.0, 0.0, 10.0, 22.0));
        assert_near(rule.fitted(flame, &METRICS, 2), glyph(0.0, 0.0, 20.0, 22.0));
    }

    #[test]
    fn a_small_icon_is_grown_to_one_cell_and_no_further_with_room_for_two() {
        let small = glyph(1.0, 6.0, 4.0, 4.0);

        let in_one = FitRule::ICON.fitted(small, &METRICS, 1);
        let in_two = FitRule::ICON.fitted(small, &METRICS, 2);

        assert_eq!((in_one.width, in_two.width), (9.6, 9.6));
    }

    #[test]
    fn a_cell_wider_than_its_font_centres_the_icon_in_it() {
        let widened = SymbolMetrics {
            cell_width: 14.0,
            glyph_inset: 2.2,
            ..METRICS
        };
        let small = glyph(1.0, 6.0, 4.0, 4.0);

        let drawn = FitRule::ICON.fitted(small, &widened, 1);

        assert!((drawn.left - 2.2).abs() < 0.0001, "{drawn:?}");
    }
}
