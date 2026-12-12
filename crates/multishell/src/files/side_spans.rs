//! Up to two parses for a file's rows, the file on disk and the committed text,
//! each side's colours moved onto the rows that show it. See
//! Docs/design/files/syntax-highlighting.md.

use std::ops::Range;

use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Span;

use super::diff_rows::{CutLine, DiffRow};

/// Parses a side's text; `kept` limits it to the stretches whose colours are used.
pub(crate) type SideHighlighter<'a> = dyn FnMut(&str, Option<&[Range<usize>]>) -> Vec<Span> + 'a;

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
pub(crate) fn highlight_rows(
    lines: &[DiffLine],
    rows: &mut [DiffRow],
    highlight: &mut SideHighlighter<'_>,
) {
    let on_disk = SideText::of(lines, |kind| kind != LineKind::Removed);
    let spans = highlight(&on_disk.text, None);
    place(&spans, &on_disk, lines, rows);
    if !lines.iter().any(|line| line.kind == LineKind::Removed) {
        return;
    }
    let committed = SideText::of(lines, |kind| kind != LineKind::Added);
    let kept = committed.removed_stretches(lines);
    if kept.is_empty() {
        return;
    }
    let spans = highlight(&committed.text, Some(&kept));
    let removed_only: Vec<Span> = Span::runs(&spans, committed.text.len())
        .into_iter()
        .filter(|span| kept.iter().any(|stretch| overlaps(stretch, &span.range)))
        .collect();
    place(&removed_only, &committed, lines, rows);
}

fn overlaps(first: &Range<usize>, second: &Range<usize>) -> bool {
    first.start < second.end && second.start < first.end
}

/// Each run split at the lines it crosses, clamped to what a cut row draws.
fn place(spans: &[Span], side: &SideText, lines: &[DiffLine], rows: &mut [DiffRow]) {
    let runs = Span::runs(spans, side.text.len());
    for (range, row) in &side.lines {
        let (Some(line), Some(drawn)) = (lines.get(*row), rows.get_mut(*row)) else {
            continue;
        };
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

    use crate::files::diff_rows::FileRows;

    fn no_colours(_: &str, _: Option<&[Range<usize>]>) -> Vec<Span> {
        Vec::new()
    }

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine::new(kind, None, None, text)
    }

    fn marking_x(
        asked: &mut Vec<(String, Option<Vec<Range<usize>>>)>,
    ) -> impl FnMut(&str, Option<&[Range<usize>]>) -> Vec<Span> + '_ {
        move |text, kept| {
            asked.push((text.to_owned(), kept.map(<[Range<usize>]>::to_vec)));
            text.match_indices('x')
                .map(|(offset, _)| Span::new(offset..offset + 1, Role::Keyword))
                .collect()
        }
    }

    #[test]
    fn an_unchanged_file_is_parsed_once_as_it_stands_on_disk() {
        let lines = vec![line(LineKind::Context, "ax"), line(LineKind::Context, "x")];
        let mut rows = FileRows::build(&lines, true, false, &mut no_colours).unified;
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
        let mut rows = FileRows::build(&lines, true, false, &mut no_colours).unified;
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
    fn a_colour_crossing_lines_is_split_onto_each_row() {
        let lines = vec![line(LineKind::Context, "ab"), line(LineKind::Context, "cd")];
        let mut rows = FileRows::build(&lines, true, false, &mut no_colours).unified;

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
        let mut rows = FileRows::build(&lines, true, false, &mut no_colours).unified;
        let mut asked = Vec::new();

        highlight_rows(&lines, &mut rows, &mut marking_x(&mut asked));

        assert_eq!(rows[0].spans, [(4..5, Role::Keyword)]);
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

        let rows = FileRows::build(&lines, true, false, &mut highlight).unified;

        assert_eq!(rows[0].spans, [(0..17, Role::Comment)]);
    }
}
