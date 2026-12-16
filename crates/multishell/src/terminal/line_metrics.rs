//! Where a font's underline, overline and strikethrough go and how thick they
//! are, by Ghostty's rules.

use super::cell_sprites::SpriteMetrics;
use super::font_lines::FontLines;
use super::grid_geometry::CellMetrics;

/// In device pixels, positions from the cell's top to the line's. An overline
/// is at the top and as thick as an underline, as box drawing's lines are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineMetrics {
    pub(crate) underline_position: i32,
    pub(crate) underline_thickness: i32,
    pub(crate) strikethrough_position: i32,
    pub(crate) strikethrough_thickness: i32,
}

impl LineMetrics {
    /// For a font of `em` device pixels whose lowercase is `x_height` tall.
    pub(crate) fn new(lines: FontLines, em: f32, x_height: f32, cell: CellMetrics) -> LineMetrics {
        let pixels = |ems: Option<f32>| ems.map(|ems| ems * em);
        let baseline = cell.baseline_pixels() as f32;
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
        LineMetrics {
            underline_position: from_top(underline_position),
            underline_thickness: whole(underline_thickness),
            strikethrough_position: from_top(strikethrough_position),
            strikethrough_thickness: whole(strikethrough_thickness),
        }
    }

    pub(crate) fn sprites(self, cell: CellMetrics) -> SpriteMetrics {
        SpriteMetrics {
            width: cell.width_pixels() as i32,
            height: cell.height_pixels() as i32,
            box_thickness: self.underline_thickness,
            underline_position: self.underline_position,
            underline_thickness: self.underline_thickness,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::grid_geometry::FaceMetrics;

    const EM: f32 = 26.0;

    fn cell() -> CellMetrics {
        let face = FaceMetrics {
            advance: 15.6,
            ascent: 26.52,
            descent: 7.8,
        };
        CellMetrics::new(face, 2.0)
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
            LineMetrics::new(lines, EM, 14.3, cell()),
            LineMetrics {
                underline_position: 30,
                underline_thickness: 2,
                strikethrough_position: 18,
                strikethrough_thickness: 1,
            }
        );
    }

    #[test]
    fn a_font_that_says_nothing_has_lines_measured_from_its_lowercase() {
        assert_eq!(
            LineMetrics::new(FontLines::default(), EM, 14.0, cell()),
            LineMetrics {
                underline_position: 28,
                underline_thickness: 3,
                strikethrough_position: 18,
                strikethrough_thickness: 3,
            }
        );
    }
}
