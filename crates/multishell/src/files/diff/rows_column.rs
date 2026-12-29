//! The columns a file's rows show in: one for Unified, one a side for Split.

use std::sync::Arc;

use multishell_core::model::review_comment::DiffSide;

use super::diff_rows::{DiffRow, FileRows};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowsColumn {
    Unified,
    Committed,
    OnDisk,
}

impl RowsColumn {
    /// Left to right.
    pub(crate) fn shown(is_split: bool) -> &'static [RowsColumn] {
        match is_split {
            false => &[RowsColumn::Unified],
            true => &[RowsColumn::Committed, RowsColumn::OnDisk],
        }
    }

    /// Those `rows` show in: a file with no line changed has one column under Split too.
    pub(crate) fn drawn(rows: &FileRows, shows_split: bool) -> &'static [RowsColumn] {
        RowsColumn::shown(shows_split && rows.split.is_some())
    }

    /// The one find searches, and Select All takes with nothing selected.
    pub(crate) fn searched(is_split: bool) -> RowsColumn {
        match is_split {
            false => RowsColumn::Unified,
            true => RowsColumn::OnDisk,
        }
    }

    /// The one under `x`, of those sharing `width` evenly.
    pub(crate) fn under(x: f32, width: f32, is_split: bool) -> RowsColumn {
        match is_split {
            false => RowsColumn::Unified,
            true if x < width / 2.0 => RowsColumn::Committed,
            true => RowsColumn::OnDisk,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            RowsColumn::Unified | RowsColumn::Committed => 0,
            RowsColumn::OnDisk => 1,
        }
    }

    pub(crate) fn is_split(self) -> bool {
        self != RowsColumn::Unified
    }

    /// The side a split's column shows; Unified shows both.
    pub(crate) fn side(self) -> Option<DiffSide> {
        match self {
            RowsColumn::Unified => None,
            RowsColumn::Committed => Some(DiffSide::Committed),
            RowsColumn::OnDisk => Some(DiffSide::OnDisk),
        }
    }

    /// Whose numbers its gutter shows.
    pub(crate) fn numbering(self) -> DiffSide {
        self.side().unwrap_or(DiffSide::OnDisk)
    }

    /// Its left edge, of columns sharing `width` evenly.
    pub(crate) fn left(self, width: f32) -> f32 {
        let count = RowsColumn::shown(self.is_split()).len();
        self.index() as f32 * width / count as f32
    }
}

/// A column's rows, `None` where the read has no split.
pub(crate) fn column_rows(rows: &FileRows, column: RowsColumn) -> Option<&Arc<Vec<DiffRow>>> {
    match column {
        RowsColumn::Unified => Some(&rows.unified),
        RowsColumn::Committed => rows.split.as_ref().map(|split| &split.committed),
        RowsColumn::OnDisk => rows.split.as_ref().map(|split| &split.on_disk),
    }
}

/// `x` across the rows area as it falls on `column`'s text, past its gutter and scrolled
/// sideways by `offset_x`.
pub(crate) fn text_x(
    x: f32,
    column: RowsColumn,
    width: f32,
    gutter_width: f32,
    offset_x: f32,
) -> f32 {
    x - column.left(width) - gutter_width + offset_x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_pointer_falls_in_the_column_under_it_and_on_that_columns_text() {
        let under = |x| RowsColumn::under(x, 800.0, true);

        assert_eq!(under(390.0), RowsColumn::Committed);
        assert_eq!(under(410.0), RowsColumn::OnDisk);
        assert_eq!(under(900.0), RowsColumn::OnDisk);
        assert_eq!(under(-3.0), RowsColumn::Committed);
        assert_eq!(text_x(450.0, RowsColumn::OnDisk, 800.0, 40.0, 5.0), 15.0);
    }

    #[test]
    fn unified_is_one_column_across_the_whole_width() {
        assert_eq!(RowsColumn::under(790.0, 800.0, false), RowsColumn::Unified);
        assert_eq!(text_x(450.0, RowsColumn::Unified, 800.0, 40.0, 5.0), 415.0);
    }

    #[test]
    fn a_columns_index_is_its_place_among_those_shown() {
        for is_split in [false, true] {
            for (index, column) in RowsColumn::shown(is_split).iter().enumerate() {
                assert_eq!((column.index(), column.is_split()), (index, is_split));
            }
        }
    }
}
