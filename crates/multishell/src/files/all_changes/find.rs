//! Find in the All changes tab: the rows shown searched, in Split the file on
//! disk's side. See docs/design/files/all-changes-tab.md.

use std::sync::Arc;

use gpui::{App, Context, Window};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::bar_refusal::BarRefusal;
use super::super::diff::across_layouts::found_across;
use super::super::diff::diff_rows::FileRows;
use super::super::diff::find_matches::{FindMatch, RowStarts, matches_in_row, row_matches};
use super::super::diff::rows_column::column_rows;
use super::super::diff::text_selection::{TextPoint, text_to_find};
use super::placement::Place;
use super::{AllChangesTab, Content, Item, ItemIndex};
use crate::find::{FindBarReport, HasFindBar, OpenFindField};

/// A file's matches by its drawn row, kept while its rows and layout stay.
pub(super) struct FileMatches {
    rows: Arc<FileRows>,
    searches_split: bool,
    matches: Arc<Vec<FindMatch>>,
    row_starts: RowStarts,
}

/// One file of a search, `start` counting the text of the files above it.
#[derive(Default)]
struct SearchedFile {
    matches: Arc<Vec<FindMatch>>,
    row_starts: RowStarts,
    start: usize,
}

/// The selected match by its file and row there, which outlive a rebuild's
/// renumbering of the items.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FoundPlace {
    pub(super) path: String,
    pub(super) row: usize,
    start: usize,
    /// In the text of all its file's rows.
    offset: usize,
}

/// A chosen match whose rows went, and the layout its row counts in.
pub(super) struct UnreadMatch {
    place: FoundPlace,
    was_split: bool,
}

impl FoundPlace {
    /// The place on the same line once the layout switches from `was_split`.
    pub(super) fn across(self, rows: &FileRows, was_split: bool) -> FoundPlace {
        let point = TextPoint {
            row: self.row,
            offset: self.start,
        };
        match found_across(rows, was_split, point) {
            Some(moved) => FoundPlace {
                row: moved.row,
                start: moved.offset,
                offset: RowStarts::of(rows.searched(!was_split)).offset_of(moved.row, moved.offset),
                ..self
            },
            None => self,
        }
    }
}

/// The tab's matches by item, in list order, from each file's by row: only
/// the rows the items show, so a folded or collapsed line is not searched.
fn item_matches<'a>(
    items: &[Item],
    matches_of: impl Fn(usize) -> &'a [FindMatch],
) -> Vec<FindMatch<ItemIndex>> {
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Item::Row { file, row } = item else {
            continue;
        };
        let in_row = matches_in_row(matches_of(*file), *row).iter();
        found.extend(in_row.map(|candidate| FindMatch {
            at: ItemIndex(index),
            range: candidate.range.clone(),
        }));
    }
    found
}

impl HasFindBar for AllChangesTab {
    fn open_find_field(&self) -> Option<&OpenFindField> {
        self.find_field.as_ref()
    }

    fn find_field_slot(&mut self) -> &mut Option<OpenFindField> {
        &mut self.find_field
    }

    fn find_text(&self) -> &str {
        &self.find.text
    }

    fn selected_text_to_find(&self, _: &App) -> Option<String> {
        let (file, selection) = self.shown_selection()?;
        text_to_find(
            column_rows(self.file_rows(file)?, selection.column)?,
            selection,
        )
    }

    fn taken_find_text_slot(&mut self) -> &mut Option<String> {
        &mut self.taken_find_text
    }

    fn search_for(&mut self, text: &str, cx: &mut Context<AllChangesTab>) {
        self.file_matches.clear();
        self.unread_match = None;
        self.find.take_matches(text, Vec::new());
        self.find_again(None);
        self.reveal_found(cx);
        self.select_found_match();
        cx.notify();
    }

    fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<AllChangesTab>) {
        self.find.step(direction);
        if self.find.selected.is_some() {
            self.unread_match = None;
        }
        self.reveal_found(cx);
        self.select_found_match();
        cx.notify();
    }

    fn forget_matches(&mut self) {
        self.find.keep_text_alone();
        self.file_matches.clear();
        self.unread_match = None;
    }
}

impl AllChangesTab {
    /// Cmd+F, which finds the selected text the first time it is asked.
    pub(crate) fn open_find_on_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        self.find_selected_text(window, cx);
        let was_up = self.find_field.is_some();
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.take_keyboard(window, cx));
        if !was_up && !self.find.text.is_empty() {
            let text = self.find.text.clone();
            self.search_for(&text, cx);
        }
        cx.notify();
    }

    /// Counted only over files read, which the tab does as they near the view.
    pub(crate) fn find_bar_report(&self) -> Option<FindBarReport> {
        self.find_field.as_ref()?;
        let count = (self.is_in_front && self.has_listed).then(|| self.find.count());
        Some(FindBarReport::new(&self.find.text, count))
    }

    /// Nothing to search until the list lands.
    pub(crate) fn refusal_to_find(&self) -> Option<BarRefusal> {
        self.refusal_to_act_on_rows()
    }

    fn reveal_found(&mut self, cx: &Context<AllChangesTab>) {
        if let Some(item) = self.find.selected_match().map(|found| found.at) {
            self.go_to_item(item.0, Place::ThirdOfTheWayDown, cx);
        }
    }

    pub(super) fn found_place(&self) -> Option<FoundPlace> {
        let found = self.find.selected_match()?;
        let Some(Item::Row { file, row }) = self.items.get(found.at.0) else {
            return None;
        };
        let path = self.path_of(*file)?;
        // Not from the file's rows, which may already be those of a later read.
        let searched = self.file_matches.get(path)?;
        let start = found.range.start;
        Some(FoundPlace {
            path: path.to_owned(),
            row: *row,
            start,
            offset: searched.row_starts.offset_of(*row, start),
        })
    }

    /// Before files lose their rows to a hide or another scope. One kept already stays, any
    /// selected since only standing in for it.
    pub(super) fn keep_found_match(&mut self) {
        if self.unread_match.is_none() {
            let was_split = self.is_split_chosen;
            self.unread_match = self
                .found_place()
                .map(|place| UnreadMatch { place, was_split });
        }
    }

    /// Where the kept match is, let go once its file is read or off the list.
    fn unread_place(&mut self) -> Option<FoundPlace> {
        let UnreadMatch { place, was_split } = self.unread_match.take()?;
        let file = self.file_of(&place.path)?;
        match &self.files.get(file)?.content {
            Content::Unread => {
                let kept = place.clone();
                self.unread_match = Some(UnreadMatch { place, was_split });
                Some(kept)
            }
            Content::Rows(rows)
                if rows.fills_both_columns() && was_split != self.is_split_chosen =>
            {
                Some(place.across(rows, was_split))
            }
            Content::Rows(_) | Content::Notice(_) | Content::PastRowCap => Some(place),
        }
    }

    /// The items just built searched again, the match nearest the one kept or at `held` selected.
    /// Counted from its file's start, as a file read above moves all below it.
    pub(super) fn find_again(&mut self, held: Option<FoundPlace>) {
        if self.find_field.is_none() || self.find.text.is_empty() {
            return;
        }
        let text = self.find.text.clone();
        let mut kept = std::mem::take(&mut self.file_matches);
        let mut by_file = Vec::with_capacity(self.files.len());
        let mut start = 0;
        for file in &self.files {
            let Some(rows) = file.content.rows() else {
                by_file.push(SearchedFile {
                    start,
                    ..SearchedFile::default()
                });
                continue;
            };
            let searches_split = self.draws_split(rows);
            let still_current = kept.remove(&file.change.path).filter(|kept| {
                Arc::ptr_eq(&kept.rows, rows) && kept.searches_split == searches_split
            });
            let current = still_current.unwrap_or_else(|| FileMatches {
                rows: rows.clone(),
                searches_split,
                matches: Arc::new(row_matches(&text, rows.searched(searches_split))),
                row_starts: RowStarts::of(rows.searched(searches_split)),
            });
            by_file.push(SearchedFile {
                matches: current.matches.clone(),
                row_starts: current.row_starts.clone(),
                start,
            });
            start += current.row_starts.end;
            self.file_matches.insert(file.change.path.clone(), current);
        }
        let matches = item_matches(&self.items, |file| {
            by_file
                .get(file)
                .map_or(&[][..], |searched| searched.matches.as_slice())
        });
        self.find.take_matches(&text, matches);
        let Some(place) = self.unread_place().or(held) else {
            return;
        };
        let Some(chosen_file) = self.file_of(&place.path) else {
            return;
        };
        let Some(chosen) = by_file.get(chosen_file) else {
            return;
        };
        let previous = chosen.start + place.offset.min(chosen.row_starts.end);
        let items = &self.items;
        let distance = |found: &FindMatch<ItemIndex>| {
            let Some(Item::Row { file, row }) = items.get(found.at.0) else {
                return None;
            };
            let searched = by_file.get(*file)?;
            let offset = searched.start + searched.row_starts.offset_of(*row, found.range.start);
            let is_in_another_file = *file != chosen_file;
            Some((is_in_another_file, offset.abs_diff(previous)))
        };
        self.find
            .select_nearest(|found| distance(found).unwrap_or((true, usize::MAX)));
    }

    /// `file`'s matches by its drawn row, and the selected one where it is there.
    pub(super) fn drawn_matches(
        &self,
        file: usize,
    ) -> Option<(Arc<Vec<FindMatch>>, Option<FindMatch>)> {
        let path = self.path_of(file)?;
        let matches = self.file_matches.get(path)?.matches.clone();
        let selected =
            self.find
                .selected_match()
                .and_then(|found| match self.items.get(found.at.0) {
                    Some(Item::Row { file: at, row }) if *at == file => Some(FindMatch {
                        at: *row,
                        range: found.range.clone(),
                    }),
                    _ => None,
                });
        Some((matches, selected))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::diff::diff_rows::tests::patched_rows;
    use super::*;

    fn found<At>(at: At, range: std::ops::Range<usize>) -> FindMatch<At> {
        FindMatch { at, range }
    }

    #[test]
    fn only_the_rows_the_items_show_are_searched_and_matches_go_by_item() {
        let items = [
            Item::Header { file: 0 },
            Item::Row { file: 0, row: 0 },
            Item::Fold {
                file: 0,
                rows: 1..3,
            },
            Item::Row { file: 0, row: 3 },
            Item::Bottom { file: 0 },
            Item::Header { file: 1 },
            Item::Bottom { file: 1 },
        ];
        let first = [
            found(0, 0..1),
            found(1, 2..3),
            found(3, 0..1),
            found(3, 4..5),
        ];
        let collapsed = [found(0, 0..1)];

        let matches = item_matches(&items, |file| match file {
            0 => &first,
            _ => &collapsed,
        });

        let expected = [(1, 0..1), (3, 0..1), (3, 4..5)];
        assert_eq!(
            matches,
            expected.map(|(item, range)| found(ItemIndex(item), range))
        );
    }

    #[test]
    fn in_split_only_the_file_on_disks_side_is_searched() {
        let rows = patched_rows(&["-let old = 1;", "+let new = 1;"]);

        let split = row_matches("let", rows.searched(true));
        let unified = row_matches("let", rows.searched(false));

        assert_eq!(split, [found(0, 0..3)]);
        assert_eq!(unified, [found(0, 0..3), found(1, 0..3)]);
    }
}
