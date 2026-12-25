//! Keeps each comment on its lines as its file is read again, by the text it
//! quotes; see docs/design/files/review-comments.md.

use std::ops::RangeInclusive;

use gpui::App;
use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::ChangesSince;

use crate::files::diff::diff_rows::DiffRow;
use crate::files::diff::find_matches::starts_of_occurrences;
use crate::review_comments::change_comments;

/// The scope whose rows a read against `since` holds: Branch falls back to
/// Modified where the project has no base.
pub(crate) fn scope_read_against(since: &ChangesSince) -> ChangeScope {
    match since {
        ChangesSince::BranchedFrom(_) => ChangeScope::Branch,
        _ => ChangeScope::Modified,
    }
}

/// After a read of `path` under `scope`, its comments follow their quotes. One
/// on the other scope's committed text is left alone, that being another file.
pub(crate) fn follow_comments(
    worktree: &WorktreeId,
    path: &str,
    rows: &[DiffRow],
    scope: ChangeScope,
    cx: &mut App,
) {
    change_comments(worktree, cx, |comments| {
        for comment in comments
            .iter_mut()
            .filter(|it| it.path == path && it.applies_under(scope))
        {
            reanchor(comment, rows);
        }
    });
}

fn reanchor(comment: &mut ReviewComment, rows: &[DiffRow]) {
    let near = *comment.lines().start();
    match nearest_block(&comment.quote, rows, comment.side, near) {
        Some(lines) => comment.anchor(lines),
        None => comment.note_lines_changed(),
    }
}

/// The lines where `quote` reads whole, the start nearest `near`, the first
/// above on a tie.
pub(crate) fn nearest_block(
    quote: &[String],
    rows: &[DiffRow],
    side: DiffSide,
    near: u32,
) -> Option<RangeInclusive<u32>> {
    let text: Vec<&str> = rows
        .iter()
        .filter(|row| row.is_on(side))
        .map(DiffRow::line)
        .collect();
    let quote: Vec<&str> = quote.iter().map(String::as_str).collect();
    let length = u32::try_from(quote.len()).ok()?;
    let first = starts_of_occurrences(&text, &quote)
        .into_iter()
        .filter_map(|start| u32::try_from(start + 1).ok())
        .min_by_key(|start| (start.abs_diff(near), *start))?;
    Some(first..=first + length - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::diff::diff_rows::tests::patched_rows;

    fn found(quote: &[&str], lines: &[&str], side: DiffSide, near: u32) -> Option<(u32, u32)> {
        let quote: Vec<String> = quote.iter().map(|it| (*it).to_owned()).collect();
        nearest_block(&quote, &patched_rows(lines).unified, side, near)
            .map(|lines| (*lines.start(), *lines.end()))
    }

    #[test]
    fn a_quote_is_found_nearest_its_lines_and_above_on_a_tie() {
        let lines = [" x", " a", " x", " b", " x"];

        assert_eq!(found(&["x"], &lines, DiffSide::OnDisk, 4), Some((3, 3)));
        assert_eq!(found(&["x"], &lines, DiffSide::OnDisk, 9), Some((5, 5)));
        assert_eq!(
            found(&["x", "b"], &lines, DiffSide::OnDisk, 1),
            Some((3, 4))
        );
        assert_eq!(found(&["b", "a"], &lines, DiffSide::OnDisk, 1), None);
    }

    #[test]
    fn each_side_is_searched_in_its_own_text_and_numbers() {
        let lines = ["+new", "-a", "+b", " c"];

        assert_eq!(
            found(&["a", "c"], &lines, DiffSide::Committed, 1),
            Some((1, 2))
        );
        assert_eq!(
            found(&["b", "c"], &lines, DiffSide::OnDisk, 1),
            Some((2, 3))
        );
        assert_eq!(found(&["a"], &lines, DiffSide::OnDisk, 1), None);
    }
}
