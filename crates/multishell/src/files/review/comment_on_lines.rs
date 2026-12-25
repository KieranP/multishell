//! A comment on lines named by number, as the helper's `review add` names them,
//! where the composer takes them from a selection.

use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;

use super::line_selection::quote_of;
use crate::files::diff::diff_rows::{DiffRow, RowKind};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UncommentableLines {
    /// The rows lack one or more of them on that side.
    NotHeld,
    /// On the committed side, and the file has lost none of them.
    NoneRemoved,
}

/// `lines` is the first and the last, as a client sent them: any two numbers.
pub(crate) fn comment_on_lines(
    rows: &[DiffRow],
    path: &str,
    scope: ChangeScope,
    side: DiffSide,
    lines: [i64; 2],
    text: &str,
) -> Result<ReviewComment, UncommentableLines> {
    let [Ok(first), Ok(last)] = lines.map(u32::try_from) else {
        return Err(UncommentableLines::NotHeld);
    };
    let lines = first..=last;
    let quote = quote_of(rows, side, &lines);
    let holds_all = u32::try_from(quote.len())
        .is_ok_and(|held| held > 0 && last.checked_sub(first) == Some(held - 1));
    if !holds_all {
        return Err(UncommentableLines::NotHeld);
    }
    let is_removed = |row: &DiffRow| {
        let number = row.number_on(DiffSide::Committed);
        row.kind == RowKind::Removed && number.is_some_and(|it| lines.contains(&it))
    };
    if side == DiffSide::Committed && !rows.iter().any(is_removed) {
        return Err(UncommentableLines::NoneRemoved);
    }
    let (path, text) = (path.to_owned(), text.to_owned());
    Ok(ReviewComment::new(path, side, scope, lines, quote, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::diff::diff_rows::tests::patched_rows;

    fn commented(side: DiffSide, lines: [i64; 2]) -> Result<Vec<String>, UncommentableLines> {
        let rows = patched_rows(&[" one", "-two", "+2", " three"]).unified;
        comment_on_lines(&rows, "a.rs", ChangeScope::Modified, side, lines, "Why?")
            .map(|comment| comment.quote)
    }

    #[test]
    fn the_lines_named_are_quoted_from_the_side_named() {
        assert_eq!(
            commented(DiffSide::OnDisk, [2, 3]),
            Ok(vec!["2".to_owned(), "three".to_owned()])
        );
        assert_eq!(
            commented(DiffSide::Committed, [1, 2]),
            Ok(vec!["one".to_owned(), "two".to_owned()])
        );
    }

    #[test]
    fn lines_the_file_lacks_are_refused_however_wide_or_backwards() {
        let widest = [i64::MIN, i64::MAX];
        for lines in [
            [3, 4],
            [4, 4],
            [0, 1],
            [0, 0],
            [3, 2],
            [-1, i64::MAX],
            widest,
        ] {
            let refused = commented(DiffSide::OnDisk, lines);
            assert_eq!(refused, Err(UncommentableLines::NotHeld), "{lines:?}");
        }
    }

    #[test]
    fn committed_lines_the_file_still_has_hold_nothing_removed() {
        assert_eq!(
            commented(DiffSide::Committed, [3, 3]),
            Err(UncommentableLines::NoneRemoved)
        );
    }
}
