//! A switch between Unified and Split keeps the top line, the selection and find's match by source
//! line, as a row number names another line in the other.

use std::sync::Arc;

use gpui::{Context, px};

use super::super::diff::across_layouts::{row_across, selection_across};
use super::super::diff::diff_rows::FileRows;
use super::super::drag_selecting::GutterDragging;
use super::AllChangesTab;
use super::held_places::ItemKey;
use super::selection::FileSelection;

impl AllChangesTab {
    /// `path`'s rows where a switch of layout moves them: a full-width file
    /// is drawn alike in both.
    fn switched_rows(&self, path: &str) -> Option<Arc<FileRows>> {
        let rows = self.file_rows(self.file_of(path)?)?;
        rows.fills_both_columns().then(|| rows.clone())
    }

    pub(super) fn switch_layout(&mut self, is_split_chosen: bool, cx: &mut Context<AllChangesTab>) {
        let was_split = self.is_split_chosen;
        if is_split_chosen == was_split {
            return;
        }
        let mut held = self.held_places();
        held.stepped = None;
        if let Some((path, key, offset)) = held.top.take() {
            let rows = self.switched_rows(&path);
            held.top = Some(match (rows, key) {
                (Some(rows), ItemKey::Row(row)) => (
                    path,
                    ItemKey::Row(row_across(&rows, was_split, row)),
                    offset,
                ),
                (Some(rows), ItemKey::Fold(start) | ItemKey::Cards(start)) => (
                    path,
                    ItemKey::Row(row_across(&rows, was_split, start)),
                    px(0.0),
                ),
                (_, key) => (path, key, offset),
            });
        }
        held.found = held
            .found
            .map(|found| match self.switched_rows(&found.path) {
                Some(rows) => found.across(&rows, was_split),
                None => found,
            });
        if let Some(held) = self.selection.take() {
            let rows = self.switched_rows(&held.path);
            self.selection = match rows {
                Some(rows) if held.selection.column.is_split() == was_split => {
                    selection_across(&rows, &held.selection).map(|selection| FileSelection {
                        path: held.path,
                        selection,
                    })
                }
                _ => Some(held),
            };
        }
        self.is_split_chosen = is_split_chosen;
        self.forget_gutter();
        self.lay_out(held, cx);
        if is_split_chosen {
            self.read_for_split(cx);
        }
    }

    /// Rows read for Unified lack some of the colours of Split's left column.
    fn read_for_split(&mut self, cx: &mut Context<AllChangesTab>) {
        for (index, file) in self.files.iter().enumerate() {
            let path = &file.change.path;
            let is_split = self
                .file_rows(index)
                .is_some_and(|rows| rows.fills_both_columns());
            if is_split || self.reads.contains_key(path) {
                self.read_queue.push(path);
            }
        }
        self.pump_reads(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::covered_window_tests::choosing_split_colours_the_left_column;
    use super::super::covered_window_tests::opened_in_all_changes;

    #[test]
    fn choosing_split_colours_its_left_column_from_the_committed_text() {
        let (mut opened, view) = opened_in_all_changes();
        choosing_split_colours_the_left_column(&mut opened, &view);
    }
}
