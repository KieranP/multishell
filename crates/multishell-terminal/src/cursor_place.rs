//! Where the cursor draws in its cell, and its size, by its shape and the font's own lines.

use super::frame::{FrameCursor, FrameCursorShape};
use super::grid_geometry::CellMetrics;
use super::line_metrics::LineMetrics;
use super::row_lines::single_underline_top;

/// Where the cursor draws from the grid's top left, and its size, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CursorRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) is_hollow: bool,
}

/// How a cursor sits in its cell, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CursorPlace {
    top: f32,
    height: f32,
    pub(crate) thickness: f32,
    /// How far a bar starts before the cell, over the edge between two.
    bar_overhang: f32,
    underline_top: f32,
}

impl CursorPlace {
    /// Ghostty draws an underline cursor where the font has its own.
    pub(crate) fn new(lines: LineMetrics, cell: CellMetrics) -> CursorPlace {
        let cell_height = cell.height_pixels() as i32;
        let spare = cell_height - lines.cursor_height;
        CursorPlace {
            top: cell.points(spare - spare / 2),
            height: cell.points(lines.cursor_height),
            thickness: cell.points(lines.cursor_thickness),
            bar_overhang: cell.points((lines.cursor_thickness + 1) / 2),
            underline_top: cell.points(single_underline_top(lines, cell_height)),
        }
    }
}

/// An unfocused pane shows a hollow block whatever the shape but the lock, as
/// Ghostty does.
pub(crate) fn cursor_rect(
    cursor: &FrameCursor,
    cell: CellMetrics,
    place: CursorPlace,
    is_focused: bool,
) -> CursorRect {
    let cells = if cursor.is_wide { 2.0 } else { 1.0 };
    let offset = cell.offset_of(f32::from(cursor.cell.column), f32::from(cursor.cell.row));
    let (x, y) = (f32::from(offset.x), f32::from(offset.y));
    let block = CursorRect {
        x,
        y: y + place.top,
        width: cell.width * cells,
        height: place.height,
        is_hollow: false,
    };
    if !is_focused && cursor.shape != FrameCursorShape::Lock {
        return CursorRect {
            is_hollow: true,
            ..block
        };
    }
    match cursor.shape {
        FrameCursorShape::Block | FrameCursorShape::Lock => block,
        FrameCursorShape::BlockHollow => CursorRect {
            is_hollow: true,
            ..block
        },
        FrameCursorShape::Bar => CursorRect {
            x: x - place.bar_overhang,
            width: place.thickness,
            ..block
        },
        FrameCursorShape::Underline => CursorRect {
            y: y + place.underline_top,
            height: place.thickness,
            ..block
        },
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::color::Rgb;

    use super::*;
    use crate::config::MetricAdjustments;
    use crate::grid_geometry::{FaceMetrics, GridCell};

    const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    fn cursor(shape: FrameCursorShape, is_wide: bool) -> FrameCursor {
        FrameCursor {
            cell: GridCell { column: 2, row: 1 },
            shape,
            blinks: false,
            is_wide,
            color: BLACK,
            text_color: BLACK,
        }
    }

    const LINES: LineMetrics = LineMetrics {
        underline_position: 30,
        underline_thickness: 2,
        strikethrough_position: 18,
        strikethrough_thickness: 2,
        overline_position: 0,
        overline_thickness: 2,
        box_thickness: 2,
        cursor_thickness: 1,
        cursor_height: 34,
    };

    fn placed(cursor: FrameCursor, lines: LineMetrics, is_focused: bool) -> CursorRect {
        let face = FaceMetrics {
            advance: 16.0,
            ascent: 26.0,
            descent: 8.0,
        };
        let cell = CellMetrics::new(face, &MetricAdjustments::default(), 2.0);
        cursor_rect(&cursor, cell, CursorPlace::new(lines, cell), is_focused)
    }

    #[test]
    fn a_focused_bar_straddles_the_cells_edge_and_an_underline_sits_where_the_fonts_does() {
        let bar = placed(cursor(FrameCursorShape::Bar, false), LINES, true);
        assert_eq!(
            (bar.x, bar.y, bar.width, bar.height),
            (15.5, 17.0, 0.5, 17.0)
        );
        let under = placed(cursor(FrameCursorShape::Underline, false), LINES, true);
        assert_eq!((under.y, under.height), (32.0, 0.5));
    }

    #[test]
    fn a_thicker_bar_is_half_before_its_cell_and_a_shorter_or_taller_one_stays_centred() {
        let bar = |cursor_thickness, cursor_height| {
            let lines = LineMetrics {
                cursor_thickness,
                cursor_height,
                ..LINES
            };
            let rect = placed(cursor(FrameCursorShape::Bar, false), lines, true);
            (rect.x, rect.y, rect.width, rect.height)
        };
        assert_eq!(bar(4, 24), (15.0, 19.5, 2.0, 12.0));
        assert_eq!(bar(1, 40), (15.5, 15.5, 0.5, 20.0));
    }

    #[test]
    fn an_unfocused_cursor_is_a_hollow_block_two_cells_wide_on_a_wide_character() {
        let rect = placed(cursor(FrameCursorShape::Bar, true), LINES, false);
        assert!(rect.is_hollow);
        assert_eq!((rect.width, rect.height), (16.0, 17.0));
    }
}
