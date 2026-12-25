//! The width a double-click on the panel's edge gives it: the Files and
//! Changes rows laid out whole. See docs/design/files/panel.md.

use std::collections::HashMap;

use super::LIST_SIDE_INSET;
use super::file_tree::FileTreeRow;

/// Measuring lays a row's text out, too slow for each of 10,000, so only the
/// likeliest widest by characters are; a text's width varies by its letters.
const MEASURED_ROWS: usize = 64;
/// A level's indent is about two characters of the panel's text.
const CHARACTERS_PER_LEVEL: usize = 2;
/// The `+` and `−` and the space between them.
const LINE_COUNT_MARKS: usize = 3;
/// The change letter's square and the space before it.
const CHANGE_LETTER_MARKS: usize = 2;
/// A comment count's speech bubble and the space before it.
const COMMENT_COUNT_MARKS: usize = 2;

fn estimated_characters(row: &FileTreeRow, pending_comments: usize) -> usize {
    let counts = row.lines.map_or(0, |(insertions, deletions)| {
        insertions.to_string().len() + deletions.to_string().len() + LINE_COUNT_MARKS
    });
    let letter = row.change.map_or(0, |_| CHANGE_LETTER_MARKS);
    let comments = match pending_comments {
        0 => 0,
        pending => pending.to_string().len() + COMMENT_COUNT_MARKS,
    };
    row.depth * CHARACTERS_PER_LEVEL
        + row.name.chars().count()
        + row
            .parent_folder
            .as_ref()
            .map_or(0, |it| it.chars().count())
        + counts
        + letter
        + comments
}

/// The rows likeliest to be widest, widest first, `pending` being each file's
/// comments to send.
fn likeliest_widest<'a>(
    rows: &'a [FileTreeRow],
    pending: &HashMap<String, usize>,
    count: usize,
) -> Vec<&'a FileTreeRow> {
    let characters = |row| estimated_characters(row, row.pending_comments(pending));
    let mut ranked: Vec<(usize, &FileTreeRow)> =
        rows.iter().map(|row| (characters(row), row)).collect();
    ranked.sort_by_key(|(characters, _)| std::cmp::Reverse(*characters));
    ranked.into_iter().take(count).map(|(_, row)| row).collect()
}

/// The list's width truncating none of `rows`, each measured by `width_of`.
pub(super) fn fitted_list_width(
    rows: &[FileTreeRow],
    pending: &HashMap<String, usize>,
    width_of: impl Fn(&FileTreeRow) -> f32,
) -> f32 {
    let widest = likeliest_widest(rows, pending, MEASURED_ROWS)
        .into_iter()
        .map(width_of)
        .fold(0.0, f32::max);
    widest + 2.0 * LIST_SIDE_INSET
}

#[cfg(test)]
mod tests {
    use multishell_git::ChangeKind;

    use super::*;

    fn row(name: &str, depth: usize) -> FileTreeRow {
        FileTreeRow {
            path: name.to_owned(),
            name: name.to_owned(),
            parent_folder: None,
            depth,
            is_folder: false,
            is_expanded: false,
            is_repository: false,
            change: None,
            lines: None,
            shows_change_dot: false,
            is_ignored: false,
            is_openable: true,
        }
    }

    #[test]
    fn the_rows_measured_are_those_with_the_most_characters_counting_indent_and_counts() {
        let deep = row("abc", 4);
        let counted = FileTreeRow {
            change: Some(ChangeKind::Modified),
            lines: Some((120, 4)),
            ..row("abcd", 0)
        };
        let rows = [row("abcdefgh", 0), deep, counted, row("a", 0)];

        let names: Vec<&str> = likeliest_widest(&rows, &HashMap::new(), 3)
            .into_iter()
            .map(|it| it.name.as_str())
            .collect();

        assert_eq!(names, ["abcd", "abc", "abcdefgh"]);
    }

    #[test]
    fn a_count_of_comments_puts_its_files_row_among_those_measured() {
        let rows = [row("abcd", 0), row("ab", 0)];
        let pending = HashMap::from([("ab".to_owned(), 3)]);

        let widest = likeliest_widest(&rows, &pending, 1);

        assert_eq!(widest[0].name, "ab");
    }

    #[test]
    fn the_list_fits_its_widest_measured_row_between_its_side_insets() {
        let rows: Vec<FileTreeRow> = (0..100).map(|it| row(&"x".repeat(it), 0)).collect();

        let none = HashMap::new();
        let width = fitted_list_width(&rows, &none, |row| row.name.len() as f32);

        assert_eq!(width, 99.0 + 2.0 * LIST_SIDE_INSET);
        assert_eq!(
            fitted_list_width(&[], &none, |_| 500.0),
            2.0 * LIST_SIDE_INSET
        );
    }
}
