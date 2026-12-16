//! Find in the All changes tab: the rows shown searched, in Split the file on
//! disk's side. See Docs/design/files/all-changes-tab.md.

use std::sync::Arc;

use gpui::{Context, Entity, Focusable, ListOffset, Window, px};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::change_steps::{BarRefusal, CONTEXT_ROWS_ABOVE_A_CHANGE};
use super::super::diff_rows::{DiffRow, FileRows};
use super::super::find_matches::{FindMatch, FindState, ranges_of};
use super::super::text_selection::{SelectedColumn, TextPoint};
use super::layout_switch::point_across;
use super::{AllChangesTab, Content, Item};
use crate::components::text_field::{TextField, TextFieldEvent};
use crate::find::{FindBarReport, new_find_field, taken_once};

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
        let column = if was_split {
            SelectedColumn::OnDisk
        } else {
            SelectedColumn::Unified
        };
        let point = TextPoint {
            row: self.row,
            offset: self.start,
        };
        match point_across(rows, column, point) {
            Some((_, moved)) => FoundPlace {
                row: moved.row,
                start: moved.offset,
                ..self
            },
            None => self,
        }
    }
}

/// The rows find searches: Split's file on disk side where the file is split.
fn searched_rows(rows: &FileRows, searches_split: bool) -> &[DiffRow] {
    match (&rows.split, searches_split) {
        (Some(split), true) => &split.on_disk,
        _ => &rows.unified,
    }
}

fn row_matches(find_text: &str, rows: &[DiffRow]) -> Vec<FindMatch> {
    rows.iter()
        .enumerate()
        .flat_map(|(row, drawn)| {
            ranges_of(find_text, &drawn.text)
                .into_iter()
                .map(move |range| FindMatch { row, range })
        })
        .collect()
}

/// The tab's matches by item, in list order, from each file's by row: only
/// the rows the items show, so a folded or collapsed line is not searched.
fn item_matches<'a>(
    items: &[Item],
    matches_of: impl Fn(usize) -> &'a [FindMatch],
) -> Vec<FindMatch> {
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let Item::Row { file, row } = item else {
            continue;
        };
        let matches = matches_of(*file);
        let first = matches.partition_point(|candidate| candidate.row < *row);
        let in_row = matches.get(first..).unwrap_or_default();
        found.extend(
            in_row
                .iter()
                .take_while(|candidate| candidate.row == *row)
                .map(|candidate| FindMatch {
                    row: index,
                    range: candidate.range.clone(),
                }),
        );
    }
    found
}

impl AllChangesTab {
    /// Cmd+F, which finds the selected text the first time it is asked.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let text = if self.focus_handle.is_focused(window) {
            taken_once(self.selected_text_to_find(), &mut self.taken_find_text)
        } else {
            None
        };
        if let Some(text) = text.filter(|text| *text != self.find.text) {
            self.show_find_text(&text, window, cx);
        }
        let field = self.find_field(window, cx);
        window.focus(&field.focus_handle(cx), cx);
        cx.notify();
    }

    fn find_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) -> Entity<TextField> {
        if let Some(field) = self.find_field.clone() {
            return field;
        }
        let field = new_find_field("", window, cx);
        self._subscriptions.push(
            cx.subscribe_in(&field, window, |view, _, event, window, cx| match event {
                TextFieldEvent::Changed(text) if *text != view.find.text => {
                    let text = text.clone();
                    view.search(&text, cx);
                }
                TextFieldEvent::Changed(_) => {}
                TextFieldEvent::Commit(_) => view.step_find(CycleDirection::Next, cx),
                TextFieldEvent::Cancel => view.close_find(window, cx),
            }),
        );
        self.find_field = Some(field.clone());
        field
    }

    /// As text typed into the bar, which opens if down; the keyboard stays
    /// where it is, as only Cmd+F claims the field.
    pub(crate) fn show_find_text(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        let field = self.find_field(window, cx);
        field.update(cx, |field, cx| field.set_text(text, cx));
        self.search(text, cx);
    }

    /// The keyboard goes back to the tab only from the field, so a helper's
    /// close over a hidden tab leaves it where it is.
    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<AllChangesTab>) {
        let had_keyboard = self
            .find_field
            .take()
            .is_some_and(|field| field.focus_handle(cx).is_focused(window));
        self.find = FindState::default();
        self.file_matches.clear();
        if had_keyboard {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// The find text while the bar is up.
    pub(crate) fn find_bar_text(&self) -> Option<&str> {
        self.find_field.as_ref().map(|_| self.find.text.as_str())
    }

    /// Counted only over files read, which the tab does as they near the view.
    pub(crate) fn find_bar_report(&self) -> Option<FindBarReport> {
        self.find_field.as_ref()?;
        Some(self.find.report(self.is_in_front && self.has_listed))
    }

    /// Nothing to search until the list lands.
    pub(crate) fn refusal_to_find(&self) -> Option<BarRefusal> {
        (!self.has_listed).then_some(BarRefusal::NotRead)
    }

    fn search(&mut self, text: &str, cx: &mut Context<AllChangesTab>) {
        self.file_matches.clear();
        self.find.take_matches(text, Vec::new(), None);
        self.find_again(None);
        self.reveal_found();
        self.select_found_match();
        cx.notify();
    }

    pub(crate) fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<AllChangesTab>) {
        self.find.step(direction);
        self.reveal_found();
        self.select_found_match();
        cx.notify();
    }

    fn reveal_found(&mut self) {
        if let Some(row) = self.find.selected_match().map(|found| found.row) {
            self.note_scrolled();
            self.list.scroll_to(ListOffset {
                item_ix: row.saturating_sub(CONTEXT_ROWS_ABOVE_A_CHANGE),
                offset_in_item: px(0.0),
            });
        }
    }

    pub(super) fn found_place(&self) -> Option<FoundPlace> {
        let found = self.find.selected_match()?;
        let Some(Item::Row { file, row }) = self.items.get(found.row) else {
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
        if self.find.text.is_empty() {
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
            let searches_split = self.shows_split && rows.offers_split();
            let still_current = kept.remove(&file.change.path).filter(|kept| {
                Arc::ptr_eq(&kept.rows, rows) && kept.searches_split == searches_split
            });
            let current = still_current.unwrap_or_else(|| FileMatches {
                rows: rows.clone(),
                searches_split,
                matches: Arc::new(row_matches(&text, searched_rows(rows, searches_split))),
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
    fn item_match_at(&self, place: &FoundPlace) -> Option<FindMatch> {
        let file = self
            .files
            .iter()
            .position(|file| file.change.path == place.path)?;
        let row = self.items.iter().position(
            |item| matches!(item, Item::Row { file: at, row } if *at == file && *row == place.row),
        );
        let item = row.or_else(|| self.header_of(&place.path))?;
        Some(FindMatch {
            row: item,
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
                .and_then(|found| match self.items.get(found.row) {
                    Some(Item::Row { file: at, row }) if *at == file => Some(FindMatch {
                        row: *row,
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

    fn found(row: usize, range: std::ops::Range<usize>) -> FindMatch {
        FindMatch { row, range }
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

        assert_eq!(matches, [found(1, 0..1), found(3, 0..1), found(3, 4..5)]);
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
        FileRows::build(&lines, false, false, &mut |_, _| Vec::new())
    }

    #[test]
    fn in_split_only_the_file_on_disks_side_is_searched() {
        let rows = split_rows();

        let split = row_matches("let", searched_rows(&rows, true));
        let unified = row_matches("let", searched_rows(&rows, false));

        assert_eq!(split, [found(0, 0..3)]);
        assert_eq!(unified, [found(0, 0..3), found(1, 0..3)]);
    }
}
