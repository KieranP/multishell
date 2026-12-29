//! Where the grid sits in a pane and how big its cells are, in points. Cells
//! are whole device pixels, as Ghostty's are, so text lands on the same pixels.

use gpui::{Pixels, Point, point, px};
use libghostty_vt::point::{self as scrollback, Coordinate};
use multishell_core::shared::terminal::TerminalSize;

use super::config::{MetricAdjustments, PaddingBalance, adjusted};

/// A cell of one screenful of rows, counted from their top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCell {
    pub column: u16,
    pub row: u16,
}

impl GridCell {
    pub(crate) fn coordinate(self) -> Coordinate {
        Coordinate {
            x: self.column,
            y: u32::from(self.row),
        }
    }

    /// Of the rows in view, where it may be of the program's screen instead.
    pub(crate) fn viewport(self) -> scrollback::Point {
        scrollback::Point::Viewport(self.coordinate())
    }
}

/// A pointer's cell in view, and its place in device pixels from the pane's top
/// left, which picks the side of a cell and whether a drag scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridPoint {
    pub cell: GridCell,
    pub x: f64,
    pub y: f64,
}

/// The font's own measurements at the pane's font size, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaceMetrics {
    pub(crate) advance: f32,
    pub(crate) ascent: f32,
    /// Below the baseline, as a positive length.
    pub(crate) descent: f32,
}

/// The cell the font alone asks for, within the one drawn, in device pixels
/// from that one's top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FontCell {
    pub(crate) top: i32,
    pub(crate) height: i32,
    pub(crate) baseline: i32,
}

/// The space the font asks for before it is rounded to whole pixels, within
/// the cell drawn, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaceBox {
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Up from the cell's bottom.
    pub(crate) bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
    /// From the cell's top to the baseline text sits on.
    pub(crate) baseline: f32,
    /// From a cell's left to where its glyph starts, centring it.
    pub(crate) glyph_inset: f32,
    pub(crate) font_cell: FontCell,
    pub(crate) face_box: FaceBox,
    scale: f32,
}

impl CellMetrics {
    /// Ghostty's rounding: width and height to the nearest device pixel, and
    /// the face centred in the cell with its baseline on a whole pixel.
    pub(crate) fn new(face: FaceMetrics, adjustments: &MetricAdjustments, scale: f32) -> Self {
        let face_height = face.ascent + face.descent;
        let font_width = face.advance.round().max(1.0) as i32;
        let font_height = face_height.round().max(1.0) as i32;
        let rounded_away = (font_height as f32 - face_height) / 2.0;
        let font_baseline = (face.descent - rounded_away).round();

        let width = adjusted(font_width, adjustments.cell_width, 1);
        let height = adjusted(font_height, adjustments.cell_height, 1);
        let sits_high = font_baseline - face.descent - rounded_away > 0.0;
        let above = half_rounded(height - font_height, sits_high);
        let below = height - font_height - above;
        let baseline_from_bottom = adjusted(
            (font_baseline as i32 + below).max(0),
            adjustments.font_baseline,
            0,
        );
        Self {
            width: width as f32 / scale,
            height: height as f32 / scale,
            baseline: (height - baseline_from_bottom) as f32 / scale,
            glyph_inset: glyph_inset(width as f32 - face.advance) / scale,
            font_cell: FontCell {
                top: above,
                height: font_height,
                baseline: above + font_height - font_baseline as i32,
            },
            face_box: FaceBox {
                width: face.advance,
                height: face_height,
                bottom: font_baseline - face.descent + below as f32,
            },
            scale,
        }
    }

    /// From the grid's top left to a cell's, or to part way into one.
    #[inline]
    pub fn offset_of(&self, column: f32, row: f32) -> Point<Pixels> {
        point(px(column * self.width), px(row * self.height))
    }

    #[inline]
    pub fn width_pixels(&self) -> u32 {
        (self.width * self.scale).round() as u32
    }

    #[inline]
    pub fn height_pixels(&self) -> u32 {
        (self.height * self.scale).round() as u32
    }

    /// `points`, in device pixels.
    pub(crate) fn pixels(&self, points: f32) -> f32 {
        points * self.scale
    }

    /// `pixels` device pixels, in points.
    pub(crate) fn points(&self, pixels: i32) -> f32 {
        pixels as f32 / self.scale
    }
}

/// An odd pixel goes on the side a face that does not sit centred needs it.
fn half_rounded(pixels: i32, rounds_up: bool) -> i32 {
    let half = pixels as f32 / 2.0;
    (if rounds_up { half.ceil() } else { half.floor() }) as i32
}

/// A cell narrower than its glyph, as `spare` below nothing makes it, moves
/// the glyph by part of a pixel alone, as in Ghostty.
fn glyph_inset(spare: f32) -> f32 {
    let half = spare / 2.0;
    if half < 0.0 { half.fract() } else { half }
}

/// The space between the pane's edges and its grid, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridInsets {
    pub left: f32,
    pub(crate) right: f32,
    pub top: f32,
    pub(crate) bottom: f32,
}

/// The grid that fits a pane of `width` by `height`, never less than one
/// cell; the space left over sits right and below, as in Ghostty.
pub(crate) fn grid_size(
    width: f32,
    height: f32,
    insets: GridInsets,
    cell: CellMetrics,
) -> TerminalSize {
    let fit = |length: f32, cell_length: f32| {
        ((length / cell_length).floor().max(1.0)).min(f32::from(u16::MAX)) as u16
    };
    TerminalSize {
        columns: fit(width - insets.left - insets.right, cell.width),
        rows: fit(height - insets.top - insets.bottom, cell.height),
        cell_width: cell.width_pixels(),
        cell_height: cell.height_pixels(),
    }
}

/// The insets with what whole cells leave over shared out, as Ghostty does: in half pixels
/// lost, and by default no more above than the sides could have.
pub(crate) fn balanced_insets(
    (width, height): (f32, f32),
    insets: GridInsets,
    cell: CellMetrics,
    size: TerminalSize,
    balance: PaddingBalance,
) -> GridInsets {
    if balance == PaddingBalance::Unbalanced {
        return insets;
    }
    let half_left_over = |length: f32, cells: u16, cell_length: f32| {
        let left_over = (length - f32::from(cells) * cell_length).max(0.0);
        (left_over * cell.scale / 2.0).floor() / cell.scale
    };
    let side = half_left_over(width, size.columns, cell.width);
    let end = half_left_over(height, size.rows, cell.height);
    let most_above = match balance {
        PaddingBalance::Equal => end,
        _ => (insets.left + insets.right + cell.width) / 2.0,
    };
    let top = end.min((most_above * cell.scale).floor() / cell.scale);
    GridInsets {
        left: side,
        right: side,
        top,
        bottom: end + (end - top),
    }
}

/// The pane in device pixels, the space Ghostty's surface positions count in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) padding_left: u32,
    pub(crate) padding_top: u32,
}

/// The pane of `width` by `height` points that holds a grid laid out by
/// `insets` and `cell`.
pub(crate) fn surface_size(
    width: f32,
    height: f32,
    insets: GridInsets,
    cell: CellMetrics,
) -> SurfaceSize {
    let pixels = |points: f32| (points * cell.scale).round().max(0.0) as u32;
    SurfaceSize {
        width: pixels(width),
        height: pixels(height),
        padding_left: pixels(insets.left),
        padding_top: pixels(insets.top),
    }
}

/// The cell under a pointer at `x`, `y` from the pane's top left, held to
/// the grid; its place is not, so a drag above the pane can ask to scroll.
pub fn cell_at(
    x: f32,
    y: f32,
    insets: GridInsets,
    cell: CellMetrics,
    size: TerminalSize,
) -> GridPoint {
    let grid_x = (x - insets.left).max(0.0);
    let grid_y = (y - insets.top).max(0.0);
    let last_column = size.columns.saturating_sub(1);
    let last_row = size.rows.saturating_sub(1);
    GridPoint {
        cell: GridCell {
            column: ((grid_x / cell.width) as u16).min(last_column),
            row: ((grid_y / cell.height) as u16).min(last_row),
        },
        x: f64::from(x * cell.scale),
        y: f64::from(y * cell.scale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MetricAdjustment;
    use crate::test_support::JETBRAINS_MONO_13_AT_2X;

    fn adjusted_cell(adjustments: &MetricAdjustments) -> CellMetrics {
        CellMetrics::new(JETBRAINS_MONO_13_AT_2X, adjustments, 2.0)
    }

    fn cell() -> CellMetrics {
        adjusted_cell(&MetricAdjustments::default())
    }

    const INSETS: GridInsets = GridInsets {
        left: 8.0,
        right: 8.0,
        top: 6.0,
        bottom: 6.0,
    };

    #[test]
    fn a_cell_rounds_to_whole_device_pixels_as_ghosttys_do() {
        let cell = cell();
        assert_eq!((cell.width, cell.height), (8.0, 17.0));
        assert_eq!(cell.baseline, 13.0);
    }

    #[test]
    fn a_taller_cell_centres_its_text_and_a_wider_one_its_glyph() {
        let taller = adjusted_cell(&MetricAdjustments {
            cell_height: Some(MetricAdjustment::Pixels(7)),
            ..MetricAdjustments::default()
        });
        assert_eq!((taller.height_pixels(), taller.baseline), (41, 15.0));
        assert_eq!(
            taller.font_cell,
            FontCell {
                top: 4,
                height: 34,
                baseline: 30,
            }
        );
        let wider = adjusted_cell(&MetricAdjustments {
            cell_width: Some(MetricAdjustment::Percent(50.0)),
            ..MetricAdjustments::default()
        });
        assert_eq!(wider.width_pixels(), 24);
        assert!((wider.glyph_inset * 2.0 - 4.2).abs() < 0.001);
    }

    #[test]
    fn a_shorter_or_narrower_cell_cuts_text_evenly_and_keeps_a_glyph_at_its_left() {
        let smaller = adjusted_cell(&MetricAdjustments {
            cell_height: Some(MetricAdjustment::Pixels(-4)),
            cell_width: Some(MetricAdjustment::Pixels(-5)),
            ..MetricAdjustments::default()
        });
        assert_eq!((smaller.height_pixels(), smaller.baseline), (30, 12.0));
        assert_eq!(smaller.font_cell.top, -2);
        assert!((smaller.glyph_inset * 2.0 + 0.3).abs() < 0.001);
    }

    #[test]
    fn moving_the_baseline_leaves_where_lines_are_measured_from() {
        let raised = adjusted_cell(&MetricAdjustments {
            font_baseline: Some(MetricAdjustment::Pixels(2)),
            ..MetricAdjustments::default()
        });
        assert_eq!(raised.baseline, 12.0);
        assert_eq!(raised.font_cell, cell().font_cell);
    }

    #[test]
    fn space_left_over_goes_on_both_sides_with_no_more_above_than_a_side_could_have() {
        let (width, height) = (820.0, 365.0);
        let size = grid_size(width, height, INSETS, cell());
        let balanced = |balance| balanced_insets((width, height), INSETS, cell(), size, balance);

        assert_eq!(balanced(PaddingBalance::Unbalanced), INSETS);
        let equal = balanced(PaddingBalance::Equal);
        assert_eq!((equal.left, equal.right), (10.0, 10.0));
        assert_eq!((equal.top, equal.bottom), (12.5, 12.5));
        let capped = balanced(PaddingBalance::Balanced);
        assert_eq!((capped.top, capped.bottom), (12.0, 13.0));
    }

    #[test]
    fn the_grid_is_as_many_whole_cells_as_fit_inside_the_padding() {
        let size = grid_size(816.0, 352.0, INSETS, cell());
        assert_eq!((size.columns, size.rows), (100, 20));
        assert_eq!((size.cell_width, size.cell_height), (16, 34));
    }

    #[test]
    fn a_pane_too_small_for_a_cell_still_has_one() {
        let size = grid_size(4.0, 4.0, INSETS, cell());
        assert_eq!((size.columns, size.rows), (1, 1));
    }

    #[test]
    fn a_pointer_finds_its_cell_and_one_past_the_grid_is_held_to_its_edge() {
        let size = grid_size(816.0, 352.0, INSETS, cell());
        let inside = cell_at(8.0 + 8.0 * 3.5, 6.0 + 17.0 * 2.5, INSETS, cell(), size);
        assert_eq!(inside.cell, GridCell { column: 3, row: 2 });
        assert_eq!(inside.x, 72.0);
        let past = cell_at(5000.0, -20.0, INSETS, cell(), size);
        assert_eq!(past.cell, GridCell { column: 99, row: 0 });
        assert_eq!(past.y, -40.0);
    }

    #[test]
    fn the_surface_is_the_whole_pane_in_device_pixels_with_its_padding() {
        let surface = surface_size(816.0, 352.0, INSETS, cell());
        assert_eq!(
            surface,
            SurfaceSize {
                width: 1632,
                height: 704,
                padding_left: 16,
                padding_top: 12,
            }
        );
    }
}
