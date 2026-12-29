//! One changed file of the All changes tab, what its box shows, and how the
//! tab's modules look a file and its rows up.

use std::sync::Arc;

use super::super::diff::diff_rows::FileRows;
use super::super::diff::rows_column::RowsColumn;
use super::super::file_reads::SplitRule;
use super::super::notice::Notice;
use super::AllChangesTab;
use crate::files_panel::ListedChange;

/// What one changed file shows in its box.
#[derive(Clone)]
pub(in crate::files) enum Content {
    Unread,
    Rows(Arc<FileRows>),
    Notice(Notice),
    /// The files before it hold as many rows as the tab keeps.
    PastRowCap,
}

impl Content {
    pub(super) fn rows(&self) -> Option<&Arc<FileRows>> {
        match self {
            Content::Rows(rows) => Some(rows),
            Content::Unread | Content::Notice(_) | Content::PastRowCap => None,
        }
    }
}

#[derive(Clone)]
pub(in crate::files) struct ChangedFile {
    pub(super) change: ListedChange,
    pub(super) content: Content,
    /// The content's read found the file gone.
    pub(super) is_file_gone: bool,
}

impl ChangedFile {
    /// A drawn row's line in the file on disk, else in the committed file.
    pub(super) fn line_number(&self, row: usize, is_split_chosen: bool) -> Option<u32> {
        let rows = self.content.rows()?;
        match (&rows.split, is_split_chosen && rows.fills_both_columns()) {
            (Some(split), true) => split
                .on_disk
                .get(row)
                .and_then(|right| right.new_number)
                .or_else(|| split.committed.get(row).and_then(|left| left.old_number)),
            _ => rows
                .unified
                .get(row)
                .and_then(|drawn| drawn.new_number.or(drawn.old_number)),
        }
    }
}

impl AllChangesTab {
    pub(super) fn file_rows(&self, file: usize) -> Option<&Arc<FileRows>> {
        self.files.get(file)?.content.rows()
    }

    pub(super) fn draws_split(&self, rows: &FileRows) -> bool {
        self.is_split_chosen && rows.fills_both_columns()
    }

    pub(super) fn split_rule(&self) -> SplitRule {
        self.is_split_chosen.then_some(FileRows::fills_both_columns)
    }

    pub(super) fn rows_and_path_of(&self, file: usize) -> Option<(Arc<FileRows>, String)> {
        let rows = self.file_rows(file)?.clone();
        Some((rows, self.path_of(file)?.to_owned()))
    }

    pub(super) fn path_of(&self, file: usize) -> Option<&str> {
        Some(&self.files.get(file)?.change.path)
    }

    pub(super) fn file_of(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|file| file.change.path == path)
    }

    /// The column find searches and Select All takes with nothing selected.
    pub(super) fn searched_column(&self, file: usize) -> Option<RowsColumn> {
        let rows = self.file_rows(file)?;
        Some(RowsColumn::searched(self.draws_split(rows)))
    }
}
