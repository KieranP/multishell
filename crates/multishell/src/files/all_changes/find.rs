//! Find in the All changes tab: the rows shown searched, in Split the file on
//! disk's side. See docs/design/files/all-changes-tab.md.

use std::sync::Arc;

use gpui::{Context, Window};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::diff::change_steps::BarRefusal;
use super::super::diff::diff_rows::FileRows;
use super::super::diff::find_matches::{FindMatch, matches_in_row, row_matches};
use super::super::diff::text_selection::TextPoint;
use super::layout_switch::found_across;
use super::placement::Place;
use super::{AllChangesTab, Content, Item, ItemIndex};
use crate::find::{FindBarReport, HasFindBar, OpenFindField, taken_once};

/// A file's matches by its drawn row, kept while its rows and layout stay.
pub(super) struct FileMatches {
    rows: Arc<FileRows>,
    searches_split: bool,
    matches: Arc<Vec<FindMatch>>,
}

/// The selected match by its file and row there, which outlive a rebuild's
/// renumbering of the items.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FoundPlace {
    pub(super) path: String,
    pub(super) row: usize,
    start: usize,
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

    fn search_typed_text(&mut self, text: &str, cx: &mut Context<AllChangesTab>) {
        self.search(text, cx);
    }

    fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<AllChangesTab>) {
        self.find.step(direction);
        self.reveal_found(cx);
        self.select_found_match();
        cx.notify();
    }

    fn forget_matches(&mut self) {
        self.find.keep_text_alone();
        self.file_matches.clear();
    }

    fn show_find_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.set_text(text, cx));
        self.search(text, cx);
    }
}

impl AllChangesTab {
    /// Cmd+F, which finds the selected text the first time it is asked.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let text = if self.is_find_field_focused(window, cx) {
            None
        } else {
            taken_once(self.selected_text_to_find(), &mut self.taken_find_text)
        };
        if let Some(text) = text.filter(|text| *text != self.find.text) {
            self.show_find_text(&text, window, cx);
        }
        let was_up = self.find_field.is_some();
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.take_keyboard(window, cx));
        if !was_up && !self.find.text.is_empty() {
            let text = self.find.text.clone();
            self.search(&text, cx);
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

    fn search(&mut self, text: &str, cx: &mut Context<AllChangesTab>) {
        self.file_matches.clear();
        self.find.take_matches(text, Vec::new(), None);
        self.find_again(None);
        self.reveal_found(cx);
        self.select_found_match();
        cx.notify();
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
        Some(FoundPlace {
            path: self.files.get(*file)?.change.path.clone(),
            row: *row,
            start: found.range.start,
        })
    }

    /// The items just built searched again, the match nearest the one at
    /// `held` selected: by item number alone, a file read above moved it.
    pub(super) fn find_again(&mut self, held: Option<FoundPlace>) {
        if self.find_field.is_none() || self.find.text.is_empty() {
            return;
        }
        let text = self.find.text.clone();
        let mut kept = std::mem::take(&mut self.file_matches);
        let mut by_file = Vec::with_capacity(self.files.len());
        for file in &self.files {
            let Content::Rows(rows) = &file.content else {
                by_file.push(Arc::default());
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
            });
            by_file.push(current.matches.clone());
            self.file_matches.insert(file.change.path.clone(), current);
        }
        let matches = item_matches(&self.items, |file| {
            by_file
                .get(file)
                .map_or(&[][..], |matches| matches.as_slice())
        });
        let previous = held.and_then(|place| self.item_match_at(&place));
        self.find.take_matches(&text, matches, previous.as_ref());
    }

    /// `place` among the items: its row's item, else its file's header.
    fn item_match_at(&self, place: &FoundPlace) -> Option<FindMatch<ItemIndex>> {
        let file = self
            .files
            .iter()
            .position(|file| file.change.path == place.path)?;
        let row = self.items.iter().position(
            |item| matches!(item, Item::Row { file: at, row } if *at == file && *row == place.row),
        );
        let item = row.or_else(|| self.header_of(&place.path))?;
        Some(FindMatch {
            at: ItemIndex(item),
            range: place.start..place.start,
        })
    }

    /// `file`'s matches by its drawn row, and the selected one where it is there.
    pub(crate) fn drawn_matches(
        &self,
        file: usize,
    ) -> Option<(Arc<Vec<FindMatch>>, Option<FindMatch>)> {
        let path = &self.files.get(file)?.change.path;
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

    fn split_rows() -> FileRows {
        let lines = [
            multishell_daemon::DiffLine::new(
                multishell_daemon::LineKind::Removed,
                Some(1),
                None,
                "let old = 1;",
            ),
            multishell_daemon::DiffLine::new(
                multishell_daemon::LineKind::Added,
                None,
                Some(1),
                "let new = 1;",
            ),
        ];
        FileRows::build(&lines, false, false)
    }

    #[test]
    fn in_split_only_the_file_on_disks_side_is_searched() {
        let rows = split_rows();

        let split = row_matches("let", rows.searched(true));
        let unified = row_matches("let", rows.searched(false));

        assert_eq!(split, [found(0, 0..3)]);
        assert_eq!(unified, [found(0, 0..3), found(1, 0..3)]);
    }
}
