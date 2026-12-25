//! The change the arrows stepped to, found again once its file is read again,
//! by its lines and not its row; see docs/design/files/file-tabs.md.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use gpui::SharedString;

use super::change_steps::changes;
use super::diff_rows::{DiffRow, RowKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeAnchor {
    /// Tells a commit or checkout, which renumbers the lines, from an edit.
    committed_digest: u64,
    committed_span: CommittedSpan,
    text_above: Option<SharedString>,
    /// Its first line with a letter or digit, as `}` repeats across a file.
    line_text: Option<SharedString>,
}

/// The committed lines either side of a change, 0 above the first and one
/// past the last below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommittedSpan {
    above: u32,
    below: u32,
}

impl CommittedSpan {
    fn of(rows: &[DiffRow], change: &Range<usize>) -> CommittedSpan {
        let past_last = || {
            rows.iter()
                .filter_map(|row| row.old_number)
                .max()
                .unwrap_or(0)
                + 1
        };
        CommittedSpan {
            above: row_above(rows, change.start)
                .and_then(|row| row.old_number)
                .unwrap_or(0),
            below: rows
                .get(change.end)
                .and_then(|row| row.old_number)
                .unwrap_or_else(past_last),
        }
    }

    fn only_adds(self) -> bool {
        self.below <= self.above + 1
    }

    /// The lines both replace, or for one only adding, the gap both fill.
    fn shared_with(self, other: CommittedSpan) -> Option<u32> {
        let shared = self
            .below
            .min(other.below)
            .checked_sub(self.above.max(other.above))?;
        let needed = if self.only_adds() || other.only_adds() {
            1
        } else {
            2
        };
        (shared >= needed).then_some(shared)
    }
}

fn row_above(rows: &[DiffRow], row: usize) -> Option<&DiffRow> {
    rows.get(row.checked_sub(1)?)
}

fn committed_digest(rows: &[DiffRow]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for row in rows.iter().filter(|row| row.kind != RowKind::Added) {
        row.source_text(0..row.text.len()).hash(&mut hasher);
    }
    hasher.finish()
}

fn all_changes(rows: &[DiffRow]) -> Vec<Range<usize>> {
    changes(rows.iter().map(|row| row.kind))
}

impl ChangeAnchor {
    /// Of Unified's `rows`, the change at `place` among them, which Split
    /// counts alike.
    pub(crate) fn of(rows: &[DiffRow], place: usize) -> Option<ChangeAnchor> {
        let change = all_changes(rows).get(place)?.clone();
        let has_word = |row: &&DiffRow| row.text.chars().any(char::is_alphanumeric);
        Some(ChangeAnchor {
            committed_digest: committed_digest(rows),
            committed_span: CommittedSpan::of(rows, &change),
            text_above: row_above(rows, change.start).map(|row| row.text.clone()),
            line_text: rows
                .get(change)?
                .iter()
                .find(has_word)
                .map(|row| row.text.clone()),
        })
    }

    /// Its place among the changes of the file read again; `None` where it
    /// has gone, a lost box costing less than one on another change.
    pub(crate) fn place_in(&self, rows: &[DiffRow]) -> Option<usize> {
        if committed_digest(rows) == self.committed_digest {
            self.place_by_committed_lines(rows)
        } else {
            self.place_by_text(rows)
        }
    }

    fn place_by_committed_lines(&self, rows: &[DiffRow]) -> Option<usize> {
        let mut widest: Option<(u32, usize)> = None;
        for (place, change) in all_changes(rows).iter().enumerate() {
            let span = CommittedSpan::of(rows, change);
            if let Some(shared) = span.shared_with(self.committed_span)
                && widest.is_none_or(|(most, _)| shared > most)
            {
                widest = Some((shared, place));
            }
        }
        widest.map(|(_, place)| place)
    }

    fn place_by_text(&self, rows: &[DiffRow]) -> Option<usize> {
        let line_text = self.line_text.as_ref()?;
        all_changes(rows)
            .iter()
            .enumerate()
            .filter(|(_, change)| {
                row_above(rows, change.start).map(|row| &row.text) == self.text_above.as_ref()
                    && rows
                        .get((*change).clone())
                        .is_some_and(|changed| changed.iter().any(|row| row.text == *line_text))
            })
            .min_by_key(|(_, change)| {
                let above = CommittedSpan::of(rows, change).above;
                above.abs_diff(self.committed_span.above)
            })
            .map(|(place, _)| place)
    }
}

#[cfg(test)]
mod tests {
    use multishell_daemon::{DiffLine, LineKind};

    use super::super::diff_rows::FileRows;
    use super::*;

    /// Each line as a patch marks it: `-` removed, `+` added, a space kept.
    fn rows(lines: &[&str]) -> Vec<DiffRow> {
        let (mut old, mut new) = (0, 0);
        let lines: Vec<DiffLine> = lines
            .iter()
            .map(|line| {
                let (mark, text) = line.split_at(1);
                let kind = match mark {
                    "-" => LineKind::Removed,
                    "+" => LineKind::Added,
                    _ => LineKind::Context,
                };
                let next = |number: &mut u32, is_counted: bool| {
                    is_counted.then(|| {
                        *number += 1;
                        *number
                    })
                };
                let old_number = next(&mut old, kind != LineKind::Added);
                let new_number = next(&mut new, kind != LineKind::Removed);
                DiffLine::new(kind, old_number, new_number, text)
            })
            .collect();
        FileRows::build(&lines, false, false).unified.to_vec()
    }

    fn carried(from: &[&str], place: usize, to: &[&str]) -> Option<usize> {
        ChangeAnchor::of(&rows(from), place)?.place_in(&rows(to))
    }

    #[test]
    fn a_change_above_it_coming_or_going_leaves_it_the_same_change() {
        let one = [" a", " b", "-c", "+C", " d"];
        let two = ["+new", " a", " b", "-c", "+C", " d"];
        assert_eq!(carried(&one, 0, &two), Some(1));
        assert_eq!(carried(&two, 1, &one), Some(0));
    }

    #[test]
    fn its_own_line_edited_again_is_still_it_and_undone_is_gone() {
        let before = [" a", "-b", "+B", " c", "-d", "+D"];
        assert_eq!(
            carried(&before, 0, &[" a", "-b", "+BB", "+more", " c", "-d", "+D"]),
            Some(0)
        );
        assert_eq!(carried(&before, 0, &[" a", " b", " c", "-d", "+D"]), None);
    }

    #[test]
    fn lines_only_added_are_held_by_the_gap_they_fill() {
        let before = [" a", "+x", " b", "+y", " c"];
        assert_eq!(
            carried(&before, 1, &[" a", " b", "+y", "+z", " c"]),
            Some(0)
        );
        assert_eq!(carried(&before, 0, &[" a", " b", "+y", " c"]), None);
    }

    #[test]
    fn it_is_still_the_same_change_once_some_of_the_lines_it_replaced_are_put_back() {
        let two_replaced = [" 1", " 2", "-3", "-4", "+3x", "+4x", " 5"];
        let first_put_back = [" 1", " 2", " 3", "-4", "+4x", " 5"];
        assert_eq!(carried(&two_replaced, 0, &first_put_back), Some(0));

        let one_replaced = [" 4", "-5", "+5x", "+5y", " 6"];
        let only_adding = [" 4", " 5", "+5y", " 6"];
        assert_eq!(carried(&one_replaced, 0, &only_adding), Some(0));
    }

    #[test]
    fn what_still_replaces_its_lines_is_it_rather_than_a_line_added_beside_them() {
        let before = [" 4", "-5", "-6", "-7", "+5x", "+6x", "+7x"];
        let added_above = [" 4", "+new", " 5", "-6", "-7", "+6x", "+7x"];
        let added_below = [" 4", "-5", "-6", "+5x", "+6x", " 7", "+tail"];
        assert_eq!(carried(&before, 0, &added_above), Some(1));
        assert_eq!(carried(&before, 0, &added_below), Some(0));
    }

    #[test]
    fn put_back_it_is_not_taken_for_an_edit_of_the_next_line() {
        let before = [" 6", "-7", "+7x", " 8", " 9"];
        assert_eq!(carried(&before, 0, &[" 6", " 7", "-8", "+8x", " 9"]), None);
    }

    #[test]
    fn after_a_commit_above_it_is_not_the_change_now_at_its_old_line_numbers() {
        let under_blank_lines = [" a", " ", "+other", " b", " ", "+boxed", " c"];
        let mut two_lines_down = vec![" new", " newer"];
        two_lines_down.extend(under_blank_lines);
        assert_eq!(carried(&under_blank_lines, 1, &two_lines_down), Some(1));

        let adding_above = ["+x", "+y", " a", "-b", "+B", " c", "-d", "+D", " e"];
        let additions_committed = [" x", " y", " a", "-b", "+B", " c", "-d", "+D", " e"];
        assert_eq!(carried(&adding_above, 2, &additions_committed), Some(1));
    }

    #[test]
    fn after_a_commit_one_opening_with_a_brace_is_found_by_its_first_line_with_a_word() {
        let before = [" a", "+}", "+return b", " c"];
        assert_eq!(
            carried(&before, 0, &[" new", " a", "+}", "+return b", " c"]),
            Some(0)
        );
    }

    #[test]
    fn after_a_commit_it_is_the_nearest_under_the_same_line_holding_its_text() {
        let before = [" a", "+x = 1", " b", " }", "+let y", " c"];
        let first_committed = [" a", " x = 1", " b", " }", "+let y", " c"];
        assert_eq!(carried(&before, 1, &first_committed), Some(0));
        assert_eq!(carried(&before, 0, &first_committed), None);
    }

    #[test]
    fn a_change_with_no_letter_or_digit_is_let_go_after_a_commit() {
        let before = ["+x", " a", "+}", " b"];
        assert_eq!(carried(&before, 1, &[" x", " a", "+}", " b"]), None);
    }
}
