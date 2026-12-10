//! What a pane shows, copied out of libghostty's render state so the element
//! paints without touching the terminal.

mod frame_cell;
mod frame_cursor;
mod frame_row;

use std::sync::Arc;

use libghostty_vt::color::Rgb;

pub(crate) use frame_cell::{CellWidth, FrameCell};
pub(crate) use frame_cursor::{FrameCursor, FrameCursorShape};
pub(crate) use frame_row::FrameRow;

/// Rows are shared with the screen's copy, so a frame where one row changed
/// copies only that row.
#[derive(Clone, Debug, Default)]
pub(crate) struct Frame {
    pub(crate) background: Rgb,
    pub(crate) rows: Vec<Arc<FrameRow>>,
    pub(crate) cursor: Option<FrameCursor>,
}
