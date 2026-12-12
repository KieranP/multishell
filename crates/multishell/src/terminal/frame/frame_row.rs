use super::frame_cell::FrameCell;

/// One row's cells, their text kept in one string each cell points into.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FrameRow {
    pub(crate) text: String,
    pub(crate) cells: Vec<FrameCell>,
}

impl FrameRow {
    pub(crate) fn cell_text(&self, cell: &FrameCell) -> &str {
        &self.text[cell.text.start as usize..cell.text.end as usize]
    }
}
