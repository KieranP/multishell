//! What a pane shows, copied out of libghostty's render state so the element
//! paints without touching the terminal.

mod frame_cell;
mod frame_cursor;
mod frame_row;
mod placed_image;

use std::sync::Arc;

use libghostty_vt::color::Rgb;

use super::grid_geometry::GridCell;

pub(crate) use frame_cell::{CellWidth, FrameCell};
pub(crate) use frame_cursor::FrameCursor;
pub use frame_cursor::{FrameCursorShape, shows_cursor};
pub use frame_row::FrameRow;
pub(crate) use placed_image::{IMAGE_BORDER, ImageSource, PlacedImage};

/// Rows are shared with the screen's copy, so a frame where one row changed
/// copies only that row.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub(crate) background: Rgb,
    pub rows: Vec<Arc<FrameRow>>,
    pub cursor: Option<FrameCursor>,
    /// The cursor's own, where in view, hidden or not.
    pub(crate) cursor_cell: Option<GridCell>,
    /// The order they are drawn in, lowest first.
    pub(crate) images: Vec<PlacedImage>,
}
