//! Up to two parses for a file's rows, the file on disk and the committed text, each side's colours
//! moved onto the rows that show it. See docs/design/files/syntax-highlighting.md.

use std::ops::Range;

use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Span;

use super::cut_line::CutLine;
use super::diff_rows::{DiffRow, RowKind};

/// Parses a side's text into runs in text order that do not overlap; `kept` limits it to the
/// stretches whose colours are used.
pub(super) type SideHighlighter<'a> = dyn FnMut(&str, Option<&[Range<usize>]>) -> Vec<Span> + 'a;

/// One side's lines joined as the highlighter reads them, whole, with where
/// each sits in that text and which row shows it.
struct SideText {
    text: String,
    lines: Vec<(Range<usize>, usize)>,
}

impl SideText {
    fn of(lines: &[DiffLine], shows: impl Fn(LineKind) -> bool) -> SideText {
        let mut text = String::new();
        let mut placed = Vec::new();
        for (row, line) in lines
            .iter()
            .enumerate()
            .filter(|(_, line)| shows(line.kind))
        {
            if !placed.is_empty() {
                text.push('\n');
            }
            let start = text.len();
            text.push_str(&line.text);
            placed.push((start..text.len(), row));
        }
        SideText {
            text,
            lines: placed,
        }
    }

    /// Each run of removed rows as one stretch, the committed side's only
    /// rows that the file on disk does not colour.
    fn removed_stretches(&self, lines: &[DiffLine]) -> Vec<Range<usize>> {
        let mut stretches: Vec<Range<usize>> = Vec::new();
        let mut previous_row_removed = false;
        for (range, row) in &self.lines {
            let is_removed = lines
                .get(*row)
                .is_some_and(|line| line.kind == LineKind::Removed);
            if is_removed {
                match stretches.last_mut() {
                    Some(last) if previous_row_removed => last.end = range.end,
                    _ => stretches.push(range.clone()),
                }
            }
            previous_row_removed = is_removed;
        }
        stretches.retain(|stretch| !stretch.is_empty());
        stretches
    }
}

/// Colours every row from the file on disk, and removed rows from the
/// committed text where there are any.
pub(super) fn highlight_rows(
    lines: &[DiffLine],
    rows: &mut [DiffRow],
    highlight: &mut SideHighlighter<'_>,
) {
    highlight_on_disk(lines, rows, highlight);
    if !lines.iter().any(|line| line.kind == LineKind::Removed) {
        return;
    }
    let committed = SideText::of(lines, |kind| kind != LineKind::Added);
    let kept = committed.removed_stretches(lines);
    if kept.is_empty() {
        return;
    }
    let runs = highlight(&committed.text, Some(&kept));
    place(&runs, &committed, lines, rows, |kind| {
        kind == LineKind::Removed
    });
}

/// As `highlight_rows`, and answers the rows in the committed text's colours
/// alone, which Split's left column shows.
pub(super) fn highlight_both_sides(
    lines: &[DiffLine],
    rows: &mut [DiffRow],
    highlight: &mut SideHighlighter<'_>,
) -> Vec<DiffRow> {
    let mut committed_rows = rows.to_vec();
    highlight_on_disk(lines, rows, highlight);
    let committed = SideText::of(lines, |kind| kind != LineKind::Added);
    let runs = highlight(&committed.text, None);
    place(&runs, &committed, lines, &mut committed_rows, |_| true);
    for (row, committed_row) in rows.iter_mut().zip(&committed_rows) {
        if row.kind == RowKind::Removed {
            row.spans.clone_from(&committed_row.spans);
        }
    }
    committed_rows
}

fn highlight_on_disk(
    lines: &[DiffLine],
    rows: &mut [DiffRow],
    highlight: &mut SideHighlighter<'_>,
) {
    let on_disk = SideText::of(lines, |kind| kind != LineKind::Removed);
    let runs = highlight(&on_disk.text, None);
    place(&runs, &on_disk, lines, rows, |_| true);
}

/// Each run split at the lines it crosses, clamped to what a cut row draws,
/// on the side's rows whose kind `takes` it.
fn place(
    runs: &[Span],
    side: &SideText,
    lines: &[DiffLine],
    rows: &mut [DiffRow],
    takes: impl Fn(LineKind) -> bool,
) {
    for (range, row) in &side.lines {
        let (Some(line), Some(drawn)) = (lines.get(*row), rows.get_mut(*row)) else {
            continue;
        };
        if !takes(line.kind) {
            continue;
        }
        let cut = CutLine::new(&line.text);
        let shown_end = range.start + cut.text.len();
        let first = runs.partition_point(|run| run.range.end <= range.start);
        for run in runs.get(first..).unwrap_or_default() {
            if run.range.start >= shown_end {
                break;
            }
            let start = run.range.start.max(range.start) - range.start;
            let end = run.range.end.min(shown_end) - range.start;
            if start < end {
                drawn.spans.push((cut.drawn_range(&(start..end)), run.role));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multishell_highlight::Role;

    use crate::files::diff::cut_line::LINE_CHARACTER_LIMIT;
    use crate::files::diff::diff_rows::FileRows;

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine::new(kind, None, None, text)
    }

    fn marking_x(
        asked: &mut Vec<(String, Option<Vec<Range<usize>>>)>,
    ) -> impl FnMut(&str, Option<&[Range<usize>]>) -> Vec<Span> + '_ {
        move |text, kept| {
            asked.push((text.to_owned(), kept.map(<[Range<usize>]>::to_vec)));
            let mut runs: Vec<Span> = Vec::new();
            for (offset, _) in text.match_indices('x') {
                match runs.last_mut() {
                    Some(run) if run.range.end == offset => run.range.end += 1,
                    _ => runs.push(Span::new(offset..offset + 1, Role::Keyword)),
                }
            }
            runs
        }
    }

    #[test]
    fn an_unchanged_file_is_parsed_once_as_it_stands_on_disk() {
        let lines = vec![line(LineKind::Context, "ax"), line(LineKind::Context, "x")];
        let mut rows = FileRows::build(&lines, true, false).unified.to_vec();
        let mut asked = Vec::new();

        highlight_rows(&lines, &mut rows, &mut marking_x(&mut asked));

        assert_eq!(asked, [("ax\nx".to_owned(), None)]);
        assert_eq!(rows[0].spans, [(1..2, Role::Keyword)]);
        assert_eq!(rows[1].spans, [(0..1, Role::Keyword)]);
    }

    #[test]
    fn removed_rows_take_the_committed_texts_colours_and_only_those_rows() {
        let lines = vec![
            line(LineKind::Context, "x"),
            line(LineKind::Removed, "xx"),
            line(LineKind::Added, "ax"),
        ];
        let mut rows = FileRows::build(&lines, true, false).unified.to_vec();
        let mut asked = Vec::new();

        highlight_rows(&lines, &mut rows, &mut marking_x(&mut asked));

        assert_eq!(
            asked[1],
            ("x\nxx".to_owned(), Some(std::iter::once(2..4).collect()))
        );
        assert_eq!(rows[0].spans, [(0..1, Role::Keyword)]);
        assert_eq!(rows[1].spans, [(0..2, Role::Keyword)]);
        assert_eq!(rows[2].spans, [(1..2, Role::Keyword)]);
    }

    #[test]
    fn a_blank_removed_line_on_its_own_has_nothing_to_colour_in_the_committed_text() {
        let blank_alone = [
            line(LineKind::Context, "a"),
            line(LineKind::Removed, ""),
            line(LineKind::Context, "b"),
        ];
        let blank_then_text = [line(LineKind::Removed, ""), line(LineKind::Removed, "c")];
        let asked_of = |lines: &[DiffLine]| {
            let mut asked = Vec::new();
            let mut rows = FileRows::build(lines, true, false).unified.to_vec();
            highlight_rows(lines, &mut rows, &mut marking_x(&mut asked));
            asked
        };

        assert_eq!(asked_of(&blank_alone), [("a\nb".to_owned(), None)]);
        assert_eq!(
            asked_of(&[&blank_alone[..], &blank_then_text[..]].concat())[1],
            (
                "a\n\nb\n\nc".to_owned(),
                Some(std::iter::once(5..7).collect())
            )
        );
    }

    fn commenting(text: &str, _: Option<&[Range<usize>]>) -> Vec<Span> {
        let start = text.find("/*");
        let end = text.find("*/").map_or(text.len(), |end| end + 2);
        let comment = start.map(|start| Span::new(start..end, Role::Comment));
        comment.into_iter().collect()
    }

    /// A comment's marks taken off the line of code between them.
    fn uncommented_lines() -> Vec<DiffLine> {
        vec![
            line(LineKind::Removed, "/*"),
            line(LineKind::Context, "code"),
            line(LineKind::Removed, "*/"),
            line(LineKind::Added, "end"),
        ]
    }

    #[test]
    fn unified_colours_code_between_a_removed_comments_marks_as_the_file_on_disk_has_it() {
        let lines = uncommented_lines();

        for shows_split in [false, true] {
            let rows = FileRows::build(&lines, true, false);
            let rows = rows.colored(&lines, shows_split, &mut commenting);

            let comment = [(0..2, Role::Comment)];
            assert_eq!(rows.unified[0].spans, comment);
            assert_eq!(rows.unified[1].spans, []);
            assert_eq!(rows.unified[2].spans, comment);
        }
    }

    #[test]
    fn split_colours_each_column_from_its_own_text() {
        let lines = uncommented_lines();

        let rows = FileRows::build(&lines, true, false).colored(&lines, true, &mut commenting);

        let split = rows.split.unwrap();
        assert_eq!(split.committed[1].text, "code");
        assert_eq!(split.committed[1].spans, [(0..4, Role::Comment)]);
        assert_eq!(split.on_disk[1].text, "code");
        assert_eq!(split.on_disk[1].spans, []);
    }

    #[test]
    fn a_colour_crossing_lines_is_split_onto_each_row() {
        let lines = vec![line(LineKind::Context, "ab"), line(LineKind::Context, "cd")];
        let mut rows = FileRows::build(&lines, true, false).unified.to_vec();

        highlight_rows(
            &lines,
            &mut rows,
            &mut |_: &str, _: Option<&[Range<usize>]>| vec![Span::new(1..4, Role::Comment)],
        );

        assert_eq!(rows[0].spans, [(1..2, Role::Comment)]);
        assert_eq!(rows[1].spans, [(0..1, Role::Comment)]);
    }

    #[test]
    fn a_colour_after_a_tab_moves_with_the_drawn_spaces() {
        let lines = vec![line(LineKind::Context, "\tx")];
        let mut rows = FileRows::build(&lines, true, false).unified.to_vec();
        let mut asked = Vec::new();

        highlight_rows(&lines, &mut rows, &mut marking_x(&mut asked));

        assert_eq!(rows[0].spans, [(4..5, Role::Keyword)]);
    }

    #[test]
    fn a_line_cut_for_display_leaves_the_row_below_its_own_colours() {
        let long = "a".repeat(LINE_CHARACTER_LIMIT + 5);
        let lines = vec![
            line(LineKind::Context, &long),
            line(LineKind::Context, "bx"),
        ];
        let mut rows = FileRows::build(&lines, true, false).unified.to_vec();

        highlight_rows(&lines, &mut rows, &mut marking_x(&mut Vec::new()));

        assert_eq!(rows[0].spans, []);
        assert_eq!(rows[1].spans, [(1..2, Role::Keyword)]);
    }

    #[test]
    fn a_rust_doc_comment_row_is_coloured_as_a_comment() {
        let lines = vec![
            line(LineKind::Context, "//! Fuzzy search."),
            line(LineKind::Context, ""),
            line(LineKind::Context, "use std::collections::HashMap;"),
        ];
        let mut highlighter = multishell_highlight::Highlighter::new();
        let mut highlight = |text: &str, _: Option<&[Range<usize>]>| {
            highlighter.highlight(text, multishell_highlight::Language::Rust)
        };

        let rows = FileRows::build(&lines, true, false)
            .colored(&lines, false, &mut highlight)
            .unified;

        assert_eq!(rows[0].spans, [(0..17, Role::Comment)]);
    }
}
