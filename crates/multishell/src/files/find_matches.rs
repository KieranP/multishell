//! A file tab's find: every match of the find text in its rows, case
//! ignored, and the one selected. Why it walks bytes: Docs/design/files/file-tabs.md.

use std::ops::Range;

use multishell_core::shared::cycle_direction::CycleDirection;

/// A match in one row, in bytes of the row's drawn text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindMatch {
    pub(crate) row: usize,
    pub(crate) range: Range<usize>,
}

/// A match found outside the tab, as git gives it: its text, and the byte of
/// the line on disk it starts at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LineMatch {
    pub(crate) text: String,
    pub(crate) column: usize,
}

/// Every match of `find_text` in `text`, case ignored, leftmost first and apart.
pub(crate) fn ranges_of(find_text: &str, text: &str) -> Vec<Range<usize>> {
    if find_text.is_empty() {
        return Vec::new();
    }
    if find_text.is_ascii() && text.is_ascii() {
        let pattern: Vec<u8> = find_text
            .bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .collect();
        let folded: Vec<u8> = text.bytes().map(|byte| byte.to_ascii_lowercase()).collect();
        let starts = starts_of_occurrences(&folded, &pattern);
        return apart(starts.into_iter().map(|start| start..start + pattern.len()));
    }
    let pattern: Vec<char> = find_text.chars().map(folded).collect();
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let folded_text: Vec<char> = characters.iter().map(|(_, c)| folded(*c)).collect();
    let starts = starts_of_occurrences(&folded_text, &pattern);
    apart(starts.into_iter().filter_map(|start| {
        let begin = characters.get(start)?.0;
        let end = characters
            .get(start + pattern.len())
            .map_or(text.len(), |(offset, _)| *offset);
        Some(begin..end)
    }))
}

/// A character's lowercase where it is one character, as most are; one
/// lowering to several keeps its own case.
fn folded(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(only), None) => only,
        _ => character,
    }
}

/// Each match ending where the next may start, as a text editor's search goes.
fn apart(found: impl Iterator<Item = Range<usize>>) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for range in found {
        if ranges.last().is_none_or(|last| range.start >= last.end) {
            ranges.push(range);
        }
    }
    ranges
}

/// Every index where `pattern` starts, overlapping ones included, in one
/// pass (Knuth-Morris-Pratt): a start-by-start scan of a repeated line took 20 s.
fn starts_of_occurrences<T: PartialEq>(text: &[T], pattern: &[T]) -> Vec<usize> {
    if pattern.is_empty() || pattern.len() > text.len() {
        return Vec::new();
    }
    let mut borders = vec![0; pattern.len()];
    let mut length = 0;
    for index in 1..pattern.len() {
        while length > 0 && pattern.get(index) != pattern.get(length) {
            length = borders.get(length - 1).copied().unwrap_or(0);
        }
        if pattern.get(index) == pattern.get(length) {
            length += 1;
        }
        if let Some(border) = borders.get_mut(index) {
            *border = length;
        }
    }
    let mut starts = Vec::new();
    length = 0;
    for (index, item) in text.iter().enumerate() {
        while length > 0 && Some(item) != pattern.get(length) {
            length = borders.get(length - 1).copied().unwrap_or(0);
        }
        if Some(item) == pattern.get(length) {
            length += 1;
        }
        if length == pattern.len() {
            starts.push(index + 1 - length);
            length = borders.get(length - 1).copied().unwrap_or(0);
        }
    }
    starts
}

/// The selected text Cmd+F puts in the field, once: it stays selected, so a
/// second Cmd+F would take it back over what was typed since.
pub(crate) fn taken_once(selected: Option<String>, taken: &mut Option<String>) -> Option<String> {
    let is_new = selected != *taken;
    taken.clone_from(&selected);
    selected.filter(|_| is_new)
}

/// A find bar as `tabs find` prints it: `total` and `selected`, from 0, are
/// `None` until the tab holds rows to count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindBarReport {
    pub(crate) text: String,
    pub(crate) total: Option<usize>,
    pub(crate) selected: Option<usize>,
}

/// The find text, its matches and the one selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FindState {
    pub(crate) text: String,
    pub(crate) matches: Vec<FindMatch>,
    pub(crate) selected: Option<usize>,
    /// Counts each step and new search, the only things that move the view.
    pub(crate) selection_moves: usize,
}

impl FindState {
    /// A new find text selects its first match; a re-read keeps the match
    /// nearest the one selected before.
    pub(crate) fn search<'a>(
        &mut self,
        text: &str,
        rows: impl Iterator<Item = &'a str>,
        is_new_text: bool,
    ) {
        let previous = self.selected_match().cloned().filter(|_| !is_new_text);
        let matches = rows
            .enumerate()
            .flat_map(|(row, drawn)| {
                ranges_of(text, drawn)
                    .into_iter()
                    .map(move |range| FindMatch { row, range })
            })
            .collect();
        self.take_matches(text, matches, previous.as_ref());
        if is_new_text {
            self.selection_moves += 1;
        }
    }

    /// Matches found for `text` elsewhere, the one nearest `previous` selected,
    /// else the first.
    pub(crate) fn take_matches(
        &mut self,
        text: &str,
        matches: Vec<FindMatch>,
        previous: Option<&FindMatch>,
    ) {
        self.text = text.to_owned();
        self.matches = matches;
        self.selected = match previous {
            Some(previous) => self.nearest(previous),
            None => (!self.matches.is_empty()).then_some(0),
        };
    }

    fn nearest(&self, previous: &FindMatch) -> Option<usize> {
        let distance = |found: &FindMatch| {
            (
                found.row.abs_diff(previous.row),
                found.range.start.abs_diff(previous.range.start),
            )
        };
        (0..self.matches.len()).min_by_key(|index| self.matches.get(*index).map(distance))
    }

    pub(crate) fn selected_match(&self) -> Option<&FindMatch> {
        self.selected.and_then(|index| self.matches.get(index))
    }

    /// Wraps at either end.
    pub(crate) fn step(&mut self, direction: CycleDirection) {
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        self.selection_moves += 1;
        self.selected = Some(match (self.selected, direction) {
            (None, CycleDirection::Next) => 0,
            (None, CycleDirection::Previous) => count - 1,
            (Some(index), CycleDirection::Next) => (index + 1) % count,
            (Some(index), CycleDirection::Previous) => (index + count - 1) % count,
        });
    }

    /// The match in `row` starting at `column`, else the row's first: a
    /// project search's, counted as a move.
    pub(crate) fn select_at(&mut self, row: usize, column: usize) {
        let exact = self
            .matches
            .iter()
            .position(|found| found.row == row && found.range.start == column);
        let in_row = || self.matches.iter().position(|found| found.row == row);
        if let Some(index) = exact.or_else(in_row) {
            self.selected = Some(index);
            self.selection_moves += 1;
        }
    }

    /// What the helper reports of the bar; a count only over rows in hand.
    pub(crate) fn report(&self, holds_rows: bool) -> FindBarReport {
        FindBarReport {
            text: self.text.clone(),
            total: holds_rows.then_some(self.matches.len()),
            selected: self.selected.filter(|_| holds_rows),
        }
    }

    /// `2/7`, or `-/7` with none selected; nothing before a find text.
    pub(crate) fn count_label(&self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        let total = self.matches.len();
        Some(match self.selected {
            Some(index) => format!("{}/{total}", index + 1),
            None => format!("-/{total}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_matches_ignore_case_and_never_overlap() {
        assert_eq!(ranges_of("aa", "AAAa"), [0..2, 2..4]);
        assert_eq!(ranges_of("Let", "let x; LET y"), [0..3, 7..10]);
    }

    #[test]
    fn a_text_past_ascii_matches_by_character_in_bytes_of_the_text() {
        assert_eq!(ranges_of("é", "café É"), [3..5, 6..8]);
        assert_eq!(ranges_of("straße", "STRASSE straße"), vec![(8..15)]);
    }

    #[test]
    fn a_long_repeated_line_is_searched_in_one_pass() {
        let text = "=".repeat(200_000);
        let find_text = format!("{}x", "=".repeat(10_000));

        assert!(ranges_of(&find_text, &text).is_empty());
    }

    #[test]
    fn an_empty_find_text_matches_nothing() {
        assert!(ranges_of("", "abc").is_empty());
    }

    #[test]
    fn a_new_find_text_selects_its_first_match_and_a_reread_keeps_the_nearest() {
        let mut find = FindState::default();
        find.search("x", ["ax", "x", "x"].into_iter(), true);
        find.step(CycleDirection::Next);
        assert_eq!(find.selected_match().map(|it| it.row), Some(1));

        find.search("x", ["x", "", "x", "x"].into_iter(), false);

        assert_eq!(find.selected_match().map(|it| it.row), Some(0));
        assert_eq!(find.count_label().as_deref(), Some("1/3"));
    }

    #[test]
    fn steps_wrap_at_either_end() {
        let mut find = FindState::default();
        find.search("a", ["a", "a"].into_iter(), true);

        find.step(CycleDirection::Previous);
        assert_eq!(find.selected, Some(1));
        find.step(CycleDirection::Next);
        assert_eq!(find.selected, Some(0));
    }

    #[test]
    fn a_project_search_selects_its_match_else_the_rows_first() {
        let mut find = FindState::default();
        find.search("ab", ["ab ab", "ab"].into_iter(), true);

        find.select_at(0, 3);
        assert_eq!(find.selected, Some(1));
        find.select_at(1, 9);
        assert_eq!(find.selected, Some(2));
    }

    #[test]
    fn a_bar_over_rows_not_in_hand_reports_its_text_but_no_count() {
        let mut find = FindState::default();
        find.search("a", ["a", "ba"].into_iter(), true);
        find.step(CycleDirection::Next);

        let counted = FindBarReport {
            text: "a".to_owned(),
            total: Some(2),
            selected: Some(1),
        };
        assert_eq!(find.report(true), counted);
        let uncounted = FindBarReport {
            total: None,
            selected: None,
            ..counted
        };
        assert_eq!(find.report(false), uncounted);
    }

    #[test]
    fn no_match_counts_as_none_selected() {
        let mut find = FindState::default();
        find.search("q", ["abc"].into_iter(), true);

        assert_eq!(find.count_label().as_deref(), Some("-/0"));
        find.search("", ["abc"].into_iter(), true);
        assert_eq!(find.count_label(), None);
    }
}
