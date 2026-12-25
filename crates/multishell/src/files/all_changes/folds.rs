//! Which of a file's rows the All changes tab shows and which it folds; see
//! docs/design/files/all-changes-tab.md.

use std::ops::Range;

/// Kept around each change, as `git diff` keeps.
const CONTEXT_ROWS: usize = 3;
/// Fewer hidden rows than this show whole, a fold row saving little.
const SHORTEST_FOLD: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stretch {
    Shown(Range<usize>),
    Folded(Range<usize>),
}

/// A file's rows cut into stretches: each unchanged run keeps three rows beside
/// a change and folds the rest, around the rows `is_held` says stay open.
pub(crate) fn stretches(is_change: &[bool], is_held: impl Fn(usize) -> bool) -> Vec<Stretch> {
    let count = is_change.len();
    let mut stretches: Vec<Stretch> = Vec::new();
    let show = |range: Range<usize>, stretches: &mut Vec<Stretch>| {
        if range.is_empty() {
            return;
        }
        match stretches.last_mut() {
            Some(Stretch::Shown(last)) if last.end == range.start => last.end = range.end,
            _ => stretches.push(Stretch::Shown(range)),
        }
    };
    let mut start = 0;
    while start < count {
        let is_changed_run = is_change.get(start).copied().unwrap_or(false);
        let end = (start..count)
            .find(|row| is_change.get(*row).copied().unwrap_or(false) != is_changed_run)
            .unwrap_or(count);
        if is_changed_run {
            show(start..end, &mut stretches);
        } else {
            let kept_above = if start > 0 { CONTEXT_ROWS } else { 0 };
            let kept_below = if end < count { CONTEXT_ROWS } else { 0 };
            let hidden_start = (start + kept_above).min(end);
            let hidden = hidden_start..end.saturating_sub(kept_below).max(hidden_start);
            show(start..hidden.start, &mut stretches);
            let mut row = hidden.start;
            while row < hidden.end {
                let is_row_held = is_held(row);
                let run_end = (row..hidden.end)
                    .find(|next| is_held(*next) != is_row_held)
                    .unwrap_or(hidden.end);
                if is_row_held || run_end - row < SHORTEST_FOLD {
                    show(row..run_end, &mut stretches);
                } else {
                    stretches.push(Stretch::Folded(row..run_end));
                }
                row = run_end;
            }
            show(hidden.end..end, &mut stretches);
        }
        start = end;
    }
    stretches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(pattern: &str) -> Vec<bool> {
        pattern.chars().map(|row| row == 'x').collect()
    }

    #[test]
    fn a_long_unchanged_run_between_changes_keeps_three_rows_each_side() {
        let found = stretches(&rows("x..........x"), |_| false);

        assert_eq!(
            found,
            [
                Stretch::Shown(0..4),
                Stretch::Folded(4..8),
                Stretch::Shown(8..12)
            ]
        );
    }

    #[test]
    fn runs_before_the_first_change_and_after_the_last_hiding_under_four_rows_show_whole() {
        assert_eq!(
            stretches(&rows("......x......"), |_| false),
            [Stretch::Shown(0..13)]
        );
    }

    #[test]
    fn hidden_rows_fewer_than_four_show_whole() {
        assert_eq!(
            stretches(&rows("x.........x"), |_| false),
            [Stretch::Shown(0..11)]
        );
    }

    #[test]
    fn rows_kept_beside_both_changes_around_a_short_run_show_once() {
        for between in 1..10 {
            let pattern = format!("x{}x", ".".repeat(between));
            assert_eq!(
                stretches(&rows(&pattern), |_| false),
                [Stretch::Shown(0..between + 2)],
                "{between} rows"
            );
        }
    }

    #[test]
    fn a_fold_the_reader_opened_shows_its_rows() {
        let found = stretches(&rows("x..........x"), |row| (4..8).contains(&row));

        assert_eq!(found, [Stretch::Shown(0..12)]);
    }

    #[test]
    fn rows_held_open_split_the_fold_around_them_and_a_piece_too_short_shows_too() {
        let held = |rows: Range<usize>| move |row| rows.contains(&row);

        assert_eq!(
            stretches(&rows("x...................."), held(10..13)),
            [
                Stretch::Shown(0..4),
                Stretch::Folded(4..10),
                Stretch::Shown(10..13),
                Stretch::Folded(13..21)
            ]
        );
        assert_eq!(
            stretches(&rows("x...................."), held(7..12)),
            [Stretch::Shown(0..12), Stretch::Folded(12..21)]
        );
    }

    #[test]
    fn a_file_with_no_change_folds_every_row() {
        assert_eq!(
            stretches(&rows("......"), |_| false),
            [Stretch::Folded(0..6)]
        );
    }

    #[test]
    fn leading_and_trailing_runs_fold_past_their_three_kept_rows() {
        let found = stretches(&rows("........x........"), |_| false);

        assert_eq!(
            found,
            [
                Stretch::Folded(0..5),
                Stretch::Shown(5..12),
                Stretch::Folded(12..17)
            ]
        );
    }
}
