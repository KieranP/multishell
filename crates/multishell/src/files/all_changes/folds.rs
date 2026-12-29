//! Which of a file's rows the All changes tab shows and which it folds; see
//! docs/design/files/all-changes-tab.md.

use std::ops::Range;

use gpui::Context;

use super::{AllChangesTab, ChangedFile};

/// Kept around each change, as `git diff` keeps.
const CONTEXT_ROWS: usize = 3;
/// Fewer hidden rows than this show whole, a fold row saving little.
const SHORTEST_FOLD: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Stretch {
    Shown(Range<usize>),
    Folded(Range<usize>),
}

/// `count` rows cut into stretches: each unchanged run keeps three rows beside a change and
/// folds the rest, around the rows `is_held` says stay open.
pub(super) fn stretches(
    changes: &[Range<usize>],
    count: usize,
    is_held: impl Fn(usize) -> bool,
) -> Vec<Stretch> {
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
    let past_the_last_row = count..count;
    for change in changes.iter().chain([&past_the_last_row]) {
        let end = change.start;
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
        show(change.clone(), &mut stretches);
        start = change.end;
    }
    stretches
}

impl AllChangesTab {
    /// Whether the reader opened the fold `row` was in.
    pub(super) fn is_row_opened(&self, file: &ChangedFile, row: usize) -> bool {
        let opened = self.opened_folds.get(&file.change.path);
        opened.is_some_and(|opened| {
            let line = file.line_number(row, self.is_split_chosen);
            line.is_some_and(|line| opened.iter().any(|lines| lines.contains(&line)))
        })
    }

    pub(super) fn open_fold(
        &mut self,
        file: usize,
        rows: &Range<usize>,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(changed) = self.files.get(file) else {
            return;
        };
        let line_of = |row| changed.line_number(row, self.is_split_chosen);
        if let (Some(first), Some(last)) = (line_of(rows.start), line_of(rows.end - 1)) {
            let opened = self.opened_folds.entry(changed.change.path.clone());
            opened.or_default().push(first..=last);
        }
        self.rebuild(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::diff::change_steps::changes;
    use super::super::super::diff::diff_rows::RowKind;
    use super::*;

    fn stretches_of(pattern: &str, is_held: impl Fn(usize) -> bool) -> Vec<Stretch> {
        let kinds = pattern.chars().map(|row| match row {
            'x' => RowKind::Added,
            _ => RowKind::Context,
        });
        stretches(&changes(kinds), pattern.len(), is_held)
    }

    #[test]
    fn a_long_unchanged_run_between_changes_keeps_three_rows_each_side() {
        let found = stretches_of("x..........x", |_| false);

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
            stretches_of("......x......", |_| false),
            [Stretch::Shown(0..13)]
        );
    }

    #[test]
    fn hidden_rows_fewer_than_four_show_whole() {
        assert_eq!(
            stretches_of("x.........x", |_| false),
            [Stretch::Shown(0..11)]
        );
    }

    #[test]
    fn rows_kept_beside_both_changes_around_a_short_run_show_once() {
        for between in 1..10 {
            let pattern = format!("x{}x", ".".repeat(between));
            assert_eq!(
                stretches_of(&pattern, |_| false),
                [Stretch::Shown(0..between + 2)],
                "{between} rows"
            );
        }
    }

    #[test]
    fn a_fold_the_reader_opened_shows_its_rows() {
        let found = stretches_of("x..........x", |row| (4..8).contains(&row));

        assert_eq!(found, [Stretch::Shown(0..12)]);
    }

    #[test]
    fn rows_held_open_split_the_fold_around_them_and_a_piece_too_short_shows_too() {
        let held = |rows: Range<usize>| move |row| rows.contains(&row);

        assert_eq!(
            stretches_of("x....................", held(10..13)),
            [
                Stretch::Shown(0..4),
                Stretch::Folded(4..10),
                Stretch::Shown(10..13),
                Stretch::Folded(13..21)
            ]
        );
        assert_eq!(
            stretches_of("x....................", held(7..12)),
            [Stretch::Shown(0..12), Stretch::Folded(12..21)]
        );
    }

    #[test]
    fn a_file_with_no_change_folds_every_row() {
        assert_eq!(stretches_of("......", |_| false), [Stretch::Folded(0..6)]);
    }

    #[test]
    fn leading_and_trailing_runs_fold_past_their_three_kept_rows() {
        let found = stretches_of("........x........", |_| false);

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
