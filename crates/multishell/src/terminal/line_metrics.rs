//! Where a font's underline, overline and strikethrough and the cursor go, and
//! how thick they are, by Ghostty's rules.

use super::cell_sprites::SpriteMetrics;
use super::config::{MetricAdjustments, adjusted};
use super::font_lines::FontLines;
use super::grid_geometry::CellMetrics;

/// In device pixels, positions from the cell's top to the line's. Overlines
/// and box drawing's lines are as thick as an underline until adjusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineMetrics {
    pub(crate) underline_position: i32,
    pub(crate) underline_thickness: i32,
    pub(crate) strikethrough_position: i32,
    pub(crate) strikethrough_thickness: i32,
    /// Above the cell where it is below nothing.
    pub(crate) overline_position: i32,
    pub(crate) overline_thickness: i32,
    pub(crate) box_thickness: i32,
    pub(crate) cursor_thickness: i32,
    /// Of a block, a hollow one and a bar, which stay centred in the cell.
    pub(crate) cursor_height: i32,
}

/// Ghostty's bar, underline and hollow cursors are one device pixel thick.
const CURSOR_THICKNESS: i32 = 1;

impl LineMetrics {
    /// For a font of `em` device pixels whose lowercase is `x_height` tall.
    pub(crate) fn new(
        lines: FontLines,
        em: f32,
        x_height: f32,
        cell: CellMetrics,
        adjustments: &MetricAdjustments,
    ) -> LineMetrics {
        let pixels = |ems: Option<f32>| ems.map(|ems| ems * em);
        let font_cell = cell.font_cell;
        let baseline = font_cell.baseline as f32;
        let underline_thickness = pixels(lines.underline_thickness)
            .filter(|thickness| *thickness > 0.0)
            .unwrap_or(0.15 * x_height);
        let strikethrough_thickness = pixels(lines.strikethrough_thickness)
            .filter(|thickness| *thickness > 0.0)
            .unwrap_or(underline_thickness);
        let underline_position = pixels(lines.underline_position).unwrap_or(-underline_thickness);
        let strikethrough_position = pixels(lines.strikethrough_position)
            .unwrap_or((x_height + strikethrough_thickness) * 0.5);
        let from_top = |above_baseline: f32| (baseline - above_baseline).round().max(0.0) as i32;
        let whole = |thickness: f32| thickness.ceil().max(1.0) as i32;
        let underline = whole(underline_thickness);
        LineMetrics {
            underline_position: adjusted(
                from_top(underline_position),
                adjustments.underline_position,
                0,
            ),
            underline_thickness: adjusted(underline, adjustments.underline_thickness, 1),
            strikethrough_position: adjusted(
                from_top(strikethrough_position),
                adjustments.strikethrough_position,
                0,
            ),
            strikethrough_thickness: adjusted(
                whole(strikethrough_thickness),
                adjustments.strikethrough_thickness,
                1,
            ),
            overline_position: adjusted(
                font_cell.top,
                adjustments.overline_position,
                -(cell.height_pixels() as i32) / 4,
            ),
            overline_thickness: adjusted(underline, adjustments.overline_thickness, 1),
            box_thickness: adjusted(underline, adjustments.box_thickness, 1),
            cursor_thickness: adjusted(CURSOR_THICKNESS, adjustments.cursor_thickness, 1),
            cursor_height: adjusted(font_cell.height, adjustments.cursor_height, 1),
        }
    }

    pub(crate) fn sprites(self, cell: CellMetrics) -> SpriteMetrics {
        SpriteMetrics {
            width: cell.width_pixels() as i32,
            height: cell.height_pixels() as i32,
            box_thickness: self.box_thickness,
            underline_position: self.underline_position,
            underline_thickness: self.underline_thickness,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::MetricAdjustment;
    use crate::terminal::grid_geometry::FaceMetrics;

    const EM: f32 = 26.0;

    const FACE: FaceMetrics = FaceMetrics {
        advance: 15.6,
        ascent: 26.52,
        descent: 7.8,
    };

    fn cell() -> CellMetrics {
        CellMetrics::new(FACE, &MetricAdjustments::default(), 2.0)
    }

    fn unadjusted(lines: FontLines, x_height: f32) -> LineMetrics {
        LineMetrics::new(lines, EM, x_height, cell(), &MetricAdjustments::default())
    }

    #[test]
    fn a_fonts_own_lines_are_rounded_to_whole_pixels_and_never_thinner_than_one() {
        let lines = FontLines {
            underline_position: Some(-0.155),
            underline_thickness: Some(0.05),
            strikethrough_position: Some(0.32),
            strikethrough_thickness: Some(0.01),
        };

        assert_eq!(
            unadjusted(lines, 14.3),
            LineMetrics {
                underline_position: 30,
                underline_thickness: 2,
                strikethrough_position: 18,
                strikethrough_thickness: 1,
                overline_position: 0,
                overline_thickness: 2,
                box_thickness: 2,
                cursor_thickness: 1,
                cursor_height: 34,
            }
        );
    }

    #[test]
    fn a_font_that_says_nothing_has_lines_measured_from_its_lowercase() {
        assert_eq!(
            unadjusted(FontLines::default(), 14.0),
            LineMetrics {
                underline_position: 28,
                underline_thickness: 3,
                strikethrough_position: 18,
                strikethrough_thickness: 3,
                overline_position: 0,
                overline_thickness: 3,
                box_thickness: 3,
                cursor_thickness: 1,
                cursor_height: 34,
            }
        );
    }

    #[test]
    fn each_line_takes_its_own_adjustment_and_follows_the_text_of_a_taller_cell() {
        let pixels = |pixels| Some(MetricAdjustment::Pixels(pixels));
        let adjustments = MetricAdjustments {
            cell_height: pixels(8),
            underline_thickness: pixels(2),
            strikethrough_position: pixels(-1),
            overline_position: pixels(-6),
            box_thickness: Some(MetricAdjustment::Percent(100.0)),
            cursor_thickness: pixels(3),
            cursor_height: pixels(-4),
            ..MetricAdjustments::default()
        };
        let cell = CellMetrics::new(FACE, &adjustments, 2.0);

        assert_eq!(
            LineMetrics::new(FontLines::default(), EM, 14.0, cell, &adjustments),
            LineMetrics {
                underline_position: 32,
                underline_thickness: 5,
                strikethrough_position: 21,
                strikethrough_thickness: 3,
                overline_position: -2,
                overline_thickness: 3,
                box_thickness: 6,
                cursor_thickness: 4,
                cursor_height: 30,
            }
        );
    }
}
