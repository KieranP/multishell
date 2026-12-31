use std::ops::Range;

use libghostty_vt::style::Underline;

use super::frame_cell::FrameCell;

/// One row's cells, their text kept in one string each cell points into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameRow {
    pub text: String,
    pub(crate) cells: Vec<FrameCell>,
    /// `window-padding-color = extend` draws it on past the grid's top or bottom.
    pub(crate) extends_over_padding: bool,
}

impl FrameRow {
    pub(crate) fn cell_text(&self, cell: &FrameCell) -> &str {
        self.text_in(&cell.text)
    }

    pub(crate) fn text_in(&self, range: &Range<u32>) -> &str {
        let bytes = range.start as usize..range.end as usize;
        self.text.get(bytes).unwrap_or_default()
    }

    /// Nothing is drawn in the cell but its background.
    pub(crate) fn is_blank(&self, cell: &FrameCell) -> bool {
        let has_line = cell.underline != Underline::None || cell.overline || cell.strikethrough;
        !has_line && self.cell_text(cell).trim().is_empty()
    }
}
