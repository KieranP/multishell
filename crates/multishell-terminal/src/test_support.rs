//! What several modules' tests are written with.

use gpui::Keystroke;

use crate::grid_geometry::{FaceMetrics, GridCell, GridPoint};
use crate::input::{KeyInput, key_input};

pub(crate) const JETBRAINS_MONO_13_AT_2X: FaceMetrics = FaceMetrics {
    advance: 15.6,
    ascent: 26.52,
    descent: 7.8,
};

pub(crate) fn pressed(keystroke: &'static str) -> KeyInput {
    key_input(&Keystroke::parse(keystroke).unwrap()).unwrap()
}

/// In cells of `screen_of`'s size, 8 by 16.
pub(crate) fn point_in_cell(column: u16, row: u16, fraction_across: f64) -> GridPoint {
    GridPoint {
        cell: GridCell { column, row },
        x: (f64::from(column) + fraction_across) * 8.0,
        y: f64::from(row) * 16.0 + 8.0,
    }
}

pub(crate) fn middle_of_cell(column: u16, row: u16) -> GridPoint {
    point_in_cell(column, row, 0.5)
}
