//! Find in a tab: every match of the find text in its rows, case
//! ignored, and the one selected. Why it walks bytes: docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::text::case_folded;
use multishell_ui::components::find_bar::MatchCount;
use unicode_segmentation::UnicodeSegmentation;

use super::diff_rows::DiffRow;

/// A match in one row, in bytes of the row's drawn text. `At` is what finds the row: its number in
/// its file, or an index of a tab's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindMatch<At = usize> {
    pub(crate) at: At,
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
    let pattern: Vec<char> = case_folded(find_text).collect();
    let mut folded_text = Vec::with_capacity(text.len());
    let mut graphemes: Vec<(usize, usize)> = Vec::new();
    for (offset, grapheme) in text.grapheme_indices(true) {
        graphemes.push((folded_text.len(), offset));
        folded_text.extend(case_folded(grapheme));
    }
    graphemes.push((folded_text.len(), text.len()));
    // Part of a letter is no match: `e` is not in `é`, however that is written.
    let offset_at = |index: usize| {
        let place = graphemes.binary_search_by_key(&index, |(start, _)| *start);
        place.ok().and_then(|at| graphemes.get(at)).map(|it| it.1)
    };
    let starts = starts_of_occurrences(&folded_text, &pattern);
    apart(
        starts
            .into_iter()
            .filter_map(|start| Some(offset_at(start)?..offset_at(start + pattern.len())?)),
    )
}

pub(crate) fn row_matches(find_text: &str, rows: &[DiffRow]) -> Vec<FindMatch> {
    rows.iter()
        .enumerate()
        .flat_map(|(row, drawn)| {
            drawn
                .drawn_ranges(|line| ranges_of(find_text, line))
                .into_iter()
                .map(move |range| FindMatch { at: row, range })
        })
        .collect()
}

/// The matches in `row`, of ones in the order of their rows.
pub(crate) fn matches_in_row(matches: &[FindMatch], row: usize) -> &[FindMatch] {
    let first = matches.partition_point(|found| found.at < row);
    let after = matches.partition_point(|found| found.at <= row);
    matches.get(first..after).unwrap_or_default()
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
pub(crate) fn starts_of_occurrences<T: PartialEq>(text: &[T], pattern: &[T]) -> Vec<usize> {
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

/// The find text, its matches and the one selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FindState<At = usize> {
    pub(crate) text: String,
    /// Shared with each draw, a file having up to one a character.
    pub(crate) matches: Arc<Vec<FindMatch<At>>>,
    pub(crate) selected: Option<usize>,
    /// Of the rows searched; none for matches found elsewhere.
    row_starts: RowStarts,
}

/// Where each row starts in the whole text of them all, and where that ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RowStarts {
    starts: Arc<Vec<usize>>,
    pub(crate) end: usize,
}

impl RowStarts {
    pub(crate) fn of(rows: &[DiffRow]) -> RowStarts {
        let mut end = 0;
        let mut starts = Vec::with_capacity(rows.len());
        for row in rows {
            starts.push(end);
            end += row.text.len() + 1;
        }
        RowStarts {
            starts: Arc::new(starts),
            end,
        }
    }

    pub(crate) fn offset_of(&self, row: usize, start: usize) -> usize {
        self.starts.get(row).copied().unwrap_or_default() + start
    }
}

impl FindState {
    /// A new find text selects its first match; a re-read keeps the match
    /// nearest the one selected before.
    pub(crate) fn search(&mut self, text: &str, rows: &[DiffRow], is_new_text: bool) {
        let previous = self.selected_match().filter(|_| !is_new_text);
        let offset_in =
            |starts: &RowStarts, found: &FindMatch| starts.offset_of(found.at, found.range.start);
        let previous = previous.map(|found| offset_in(&self.row_starts, found));
        self.take_matches(text, row_matches(text, rows));
        self.row_starts = RowStarts::of(rows);
        if let Some(previous) = previous {
            let starts = self.row_starts.clone();
            self.select_nearest(|found| offset_in(&starts, found).abs_diff(previous));
        }
    }

    /// The selected match at its line's place in `rows`, another layout's, for the next search to
    /// pick the one nearest there.
    pub(crate) fn move_selected(&mut self, row: usize, start: usize, rows: &[DiffRow]) {
        self.row_starts = RowStarts::of(rows);
        let matches = Arc::make_mut(&mut self.matches);
        if let Some(found) = self.selected.and_then(|index| matches.get_mut(index)) {
            *found = FindMatch {
                at: row,
                range: start..start,
            };
        }
    }

    /// Selects the match in `row` starting at `column`, else the row's first;
    /// false where the row has none.
    pub(crate) fn select_at(&mut self, row: usize, column: usize) -> bool {
        let exact = self
            .matches
            .iter()
            .position(|found| found.at == row && found.range.start == column);
        let in_row = || self.matches.iter().position(|found| found.at == row);
        let found = exact.or_else(in_row);
        self.selected = found.or(self.selected);
        found.is_some()
    }
}

impl<At> FindState<At> {
    /// Matches found for `text` elsewhere, the first selected.
    pub(crate) fn take_matches(&mut self, text: &str, matches: Vec<FindMatch<At>>) {
        self.text = text.to_owned();
        self.selected = (!matches.is_empty()).then_some(0);
        self.matches = Arc::new(matches);
        self.row_starts = RowStarts::default();
    }

    /// By offsets in the whole text: by rows, a line added above ties the match with the one it
    /// brings.
    pub(crate) fn select_nearest<Distance: Ord>(
        &mut self,
        distance: impl Fn(&FindMatch<At>) -> Distance,
    ) {
        self.selected =
            (0..self.matches.len()).min_by_key(|index| self.matches.get(*index).map(&distance));
    }

    /// As its bar closes, for Cmd+F to bring back.
    pub(crate) fn keep_text_alone(&mut self) {
        self.matches = Arc::default();
        self.selected = None;
    }

    pub(crate) fn selected_match(&self) -> Option<&FindMatch<At>> {
        self.selected.and_then(|index| self.matches.get(index))
    }

    /// Wraps at either end.
    pub(crate) fn step(&mut self, direction: CycleDirection) {
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        self.selected = Some(match (self.selected, direction) {
            (None, CycleDirection::Next) => 0,
            (None, CycleDirection::Previous) => count - 1,
            (Some(index), CycleDirection::Next) => (index + 1) % count,
            (Some(index), CycleDirection::Previous) => (index + count - 1) % count,
        });
    }

    pub(crate) fn count(&self) -> MatchCount {
        MatchCount {
            selected: self.selected,
            total: self.matches.len(),
        }
    }

    /// Nothing before a find text.
    pub(crate) fn shown_count(&self) -> Option<MatchCount> {
        (!self.text.is_empty()).then(|| self.count())
    }
}

#[cfg(test)]
mod tests {
    use super::super::diff_rows::tests::patched_rows;
    use super::*;

    fn search(find: &mut FindState, text: &str, lines: &[&str], is_new_text: bool) {
        let unchanged: Vec<String> = lines.iter().map(|line| format!(" {line}")).collect();
        find.search(text, &patched_rows(&unchanged).unified, is_new_text);
    }

    #[test]
    fn ascii_matches_ignore_case_and_never_overlap() {
        assert_eq!(ranges_of("aa", "AAAa"), [0..2, 2..4]);
        assert_eq!(ranges_of("Let", "let x; LET y"), [0..3, 7..10]);
    }

    #[test]
    fn a_text_past_ascii_matches_in_bytes_of_the_text() {
        assert_eq!(ranges_of("é", "café É"), [3..5, 6..8]);
        assert_eq!(ranges_of("straße", "STRASSE straße"), [0..7, 8..15]);
    }

    #[test]
    fn a_letter_is_found_however_its_accents_and_case_are_written_as_foundation_finds_it() {
        let cases: [(&str, &str, &[&str]); 12] = [
            (
                "é",
                "Café cafe\u{301} CAFE\u{301} e",
                &["é", "e\u{301}", "E\u{301}"],
            ),
            ("e\u{301}", "É e", &["É"]),
            ("e", "cafe\u{301} é e", &["e"]),
            ("cafe", "cafe\u{301} cafe", &["cafe"]),
            ("e\u{301}\u{323}", "e\u{323}\u{301}", &["e\u{323}\u{301}"]),
            ("ss", "Straße STRASSE", &["ß", "SS"]),
            ("s", "ß S", &["S"]),
            ("fi", "ﬁ FI", &["ﬁ", "FI"]),
            ("k", "\u{212A}elvin", &["\u{212A}"]),
            ("i", "ı İ I", &["I"]),
            ("σ", "ς Σ", &["ς", "Σ"]),
            ("가", "\u{1100}\u{1161}", &["\u{1100}\u{1161}"]),
        ];
        for (find_text, text, expected) in cases {
            let found: Vec<&str> = ranges_of(find_text, text)
                .into_iter()
                .map(|range| &text[range])
                .collect();
            assert_eq!(found, expected, "{find_text} in {text}");
        }
    }

    #[test]
    fn a_long_repeated_line_is_searched_in_one_pass() {
        let text = "=".repeat(200_000);
        let find_text = format!("{}x", "=".repeat(10_000));

        assert!(ranges_of(&find_text, &text).is_empty());
    }

    #[test]
    fn a_rows_matches_are_a_stretch_of_the_files() {
        let lines = ["ab ab", "none", "ab"];
        let mut find = FindState::default();
        search(&mut find, "ab", &lines, true);

        let of_row = |row: usize| {
            let found = matches_in_row(&find.matches, row);
            (!found.is_empty()).then(|| find.matches.as_ptr_range().contains(&found.as_ptr()))
        };

        assert_eq!(
            [0, 1, 2, 3].map(of_row),
            [Some(true), None, Some(true), None]
        );
        assert_eq!(matches_in_row(&find.matches, 0).len(), 2);
        assert_eq!(matches_in_row(&find.matches, 2), &find.matches[2..]);
    }

    #[test]
    fn an_empty_find_text_matches_nothing() {
        assert!(ranges_of("", "abc").is_empty());
    }

    #[test]
    fn a_new_find_text_selects_its_first_match_and_a_reread_keeps_the_nearest() {
        let mut find = FindState::default();
        search(&mut find, "x", &["ax", "x", "x"], true);
        find.step(CycleDirection::Next);
        assert_eq!(find.selected_match().map(|it| it.at), Some(1));

        search(&mut find, "x", &["x", "", "x", "x"], false);

        assert_eq!(find.selected_match().map(|it| it.at), Some(2));
        assert_eq!(
            find.shown_count().map(MatchCount::label).as_deref(),
            Some("2/3")
        );
    }

    #[test]
    fn a_line_added_above_the_selected_match_leaves_it_selected() {
        let mut find = FindState::default();
        search(&mut find, "a", &["xxxx", "a"], true);

        search(&mut find, "a", &["a", "xxxx", "a"], false);

        assert_eq!(find.selected_match().map(|it| it.at), Some(2));
    }

    #[test]
    fn steps_wrap_at_either_end() {
        let mut find = FindState::default();
        search(&mut find, "a", &["a", "a"], true);

        find.step(CycleDirection::Previous);
        assert_eq!(find.selected, Some(1));
        find.step(CycleDirection::Next);
        assert_eq!(find.selected, Some(0));
    }

    #[test]
    fn a_project_search_selects_its_match_else_the_rows_first() {
        let mut find = FindState::default();
        search(&mut find, "ab", &["ab ab", "ab"], true);

        assert!(find.select_at(0, 3));
        assert_eq!(find.selected, Some(1));
        assert!(find.select_at(1, 9));
        assert_eq!(find.selected, Some(2));
        assert!(!find.select_at(5, 0));
        assert_eq!(find.selected, Some(2));
    }

    #[test]
    fn no_match_counts_as_none_of_none() {
        let mut find = FindState::default();
        search(&mut find, "q", &["abc"], true);

        assert_eq!(
            find.shown_count().map(MatchCount::label).as_deref(),
            Some("0/0")
        );
        search(&mut find, "", &["abc"], true);
        assert_eq!(find.shown_count(), None);
    }
}
