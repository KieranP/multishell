//! Where the grid sits in a pane and how big its cells are, in points. Cells
//! are whole device pixels, as Ghostty's are, so text lands on the same pixels.

use multishell_daemon::TerminalSize;

use super::screen::GridPoint;

/// The font's own measurements at the pane's font size, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaceMetrics {
    pub(crate) advance: f32,
    pub(crate) ascent: f32,
    /// Below the baseline, as a positive length.
    pub(crate) descent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellMetrics {
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// From the cell's top to the baseline text sits on.
    pub(crate) baseline: f32,
    scale: f32,
}

impl CellMetrics {
    /// Ghostty's rounding: width and height to the nearest device pixel, and
    /// the face centred in the cell with its baseline on a whole pixel.
    pub(crate) fn new(face: FaceMetrics, scale: f32) -> Self {
        let face_height = face.ascent + face.descent;
        let width = face.advance.round().max(1.0);
        let height = face_height.round().max(1.0);
        let baseline_from_bottom = (face.descent - (height - face_height) / 2.0).round();
        Self {
            width: width / scale,
            height: height / scale,
            baseline: (height - baseline_from_bottom) / scale,
            scale,
        }
    }

    pub(crate) fn width_pixels(&self) -> u32 {
        (self.width * self.scale).round() as u32
    }

    pub(crate) fn height_pixels(&self) -> u32 {
        (self.height * self.scale).round() as u32
    }

    pub(crate) fn baseline_pixels(&self) -> u32 {
        (self.baseline * self.scale).round() as u32
    }

    /// `pixels` device pixels, in points.
    pub(crate) fn points(&self, pixels: i32) -> f32 {
        pixels as f32 / self.scale
    }
}

/// The space between the pane's edges and its grid, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridInsets {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) top: f32,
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

/// The pane in device pixels, the space Ghostty's surface positions count in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SurfaceSize {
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
pub(crate) fn cell_at(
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
        column: ((grid_x / cell.width) as u16).min(last_column),
        row: ((grid_y / cell.height) as u16).min(last_row),
        x: f64::from(x * cell.scale),
        y: f64::from(y * cell.scale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JETBRAINS_MONO_13_AT_2X: FaceMetrics = FaceMetrics {
        advance: 15.6,
        ascent: 26.52,
        descent: 7.8,
    };

    fn cell() -> CellMetrics {
        CellMetrics::new(JETBRAINS_MONO_13_AT_2X, 2.0)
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
        assert_eq!((inside.column, inside.row), (3, 2));
        assert_eq!(inside.x, 72.0);
        let past = cell_at(5000.0, -20.0, INSETS, cell(), size);
        assert_eq!((past.column, past.row), (99, 0));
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
