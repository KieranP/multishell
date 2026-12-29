//! The lines drawn through a row's cells, under its text and over it.

use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;

use super::frame::{FrameCell, FrameRow};
use super::line_metrics::LineMetrics;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineKind {
    Underline(Underline),
    Overline,
    Strikethrough,
}

/// Neighbouring cells that one line runs through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineSpan {
    pub(crate) column: u16,
    pub(crate) cells: u16,
    pub(crate) kind: LineKind,
    pub(crate) color: Rgb,
    pub(crate) is_faint: bool,
}

/// Under the text, so a coloured line leaves descenders readable.
pub(crate) fn lines_under_text(row: &FrameRow) -> Vec<LineSpan> {
    let mut spans = line_spans(row, |cell| {
        (cell.underline != Underline::None).then(|| {
            let color = cell.underline_color.unwrap_or(cell.foreground);
            (LineKind::Underline(cell.underline), color)
        })
    });
    spans.extend(line_spans(row, |cell| {
        cell.overline
            .then_some((LineKind::Overline, cell.foreground))
    }));
    spans
}

pub(crate) fn lines_over_text(row: &FrameRow) -> Vec<LineSpan> {
    line_spans(row, |cell| {
        cell.strikethrough
            .then_some((LineKind::Strikethrough, cell.foreground))
    })
}

fn line_spans(
    row: &FrameRow,
    line: impl Fn(&FrameCell) -> Option<(LineKind, Rgb)>,
) -> Vec<LineSpan> {
    let mut spans: Vec<LineSpan> = Vec::new();
    for (column, cell) in row.cells.iter().enumerate() {
        let Some((kind, color)) = line(cell) else {
            continue;
        };
        let span = LineSpan {
            column: column as u16,
            cells: 1,
            kind,
            color,
            is_faint: cell.faint,
        };
        match spans.last_mut() {
            Some(last) if last.runs_on_to(&span) => last.cells += 1,
            _ => spans.push(span),
        }
    }
    spans
}

impl LineSpan {
    fn runs_on_to(&self, next: &LineSpan) -> bool {
        self.column + self.cells == next.column
            && (self.kind, self.color, self.is_faint) == (next.kind, next.color, next.is_faint)
    }

    /// The part of the line in `columns`, and what is left either side of it.
    pub(crate) fn split_by(self, columns: std::ops::Range<u16>) -> [LineSpan; 3] {
        let (start, end) = (self.column, self.column + self.cells);
        let part = |from: u16, to: u16| LineSpan {
            column: from,
            cells: to.saturating_sub(from),
            ..self
        };
        let from = columns.start.clamp(start, end);
        let to = columns.end.clamp(from, end);
        [part(from, to), part(start, from), part(to, end)]
    }
}

/// How far below its cell an underline may reach, as a font may put its own far down.
pub(crate) fn underline_overhang(cell_height: i32) -> i32 {
    cell_height / 4
}

fn lowest_underline_end(cell_height: i32) -> i32 {
    cell_height + underline_overhang(cell_height)
}

pub(crate) fn single_underline_top(lines: LineMetrics, cell_height: i32) -> i32 {
    lines
        .underline_position
        .min(lowest_underline_end(cell_height) - lines.underline_thickness)
}

/// The top and thickness of each straight line of `kind`, in device pixels
/// from the cell's top. None for an underline whose pattern repeats by cell.
pub(crate) fn straight_lines(
    kind: LineKind,
    lines: LineMetrics,
    cell_height: i32,
) -> [Option<(i32, i32)>; 2] {
    let thickness = lines.underline_thickness;
    match kind {
        LineKind::Underline(Underline::Single) => [
            Some((single_underline_top(lines, cell_height), thickness)),
            None,
        ],
        LineKind::Underline(Underline::Double) => {
            let middle = lines
                .underline_position
                .min(lowest_underline_end(cell_height) - 2 * thickness);
            [
                Some(((middle - thickness).max(0), thickness)),
                Some((middle + thickness, thickness)),
            ]
        }
        LineKind::Underline(_) => [None, None],
        LineKind::Overline => [
            Some((lines.overline_position, lines.overline_thickness)),
            None,
        ],
        LineKind::Strikethrough => [
            Some((lines.strikethrough_position, lines.strikethrough_thickness)),
            None,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TerminalSettings;
    use crate::screen::tests::screen_of;

    const LINES: LineMetrics = LineMetrics {
        underline_position: 30,
        underline_thickness: 2,
        strikethrough_position: 18,
        strikethrough_thickness: 1,
        overline_position: 0,
        overline_thickness: 2,
        box_thickness: 2,
        cursor_thickness: 1,
        cursor_height: 34,
    };

    fn row_of(output: &str) -> FrameRow {
        let mut screen = screen_of(20, 2, &TerminalSettings::default());
        screen.write(output.as_bytes());
        FrameRow::clone(&screen.frame().rows[0])
    }

    fn places(spans: &[LineSpan]) -> Vec<(u16, u16, LineKind)> {
        spans
            .iter()
            .map(|span| (span.column, span.cells, span.kind))
            .collect()
    }

    #[test]
    fn one_underline_runs_through_words_blanks_and_wide_characters_until_its_style_changes() {
        let row = row_of("\x1b[4ma b漢\x1b[4:3mcd\x1b[0me");

        assert_eq!(
            places(&lines_under_text(&row)),
            [
                (0, 5, LineKind::Underline(Underline::Single)),
                (5, 2, LineKind::Underline(Underline::Curly)),
            ]
        );
    }

    #[test]
    fn an_underline_takes_its_own_colour_and_the_texts_without_one() {
        let row = row_of("\x1b[31;4mr\x1b[58;2;1;2;3mc\x1b[0m");
        let spans = lines_under_text(&row);

        assert_eq!(spans[0].color, row.cells[0].foreground);
        assert_eq!(spans[1].color, Rgb { r: 1, g: 2, b: 3 });
    }

    #[test]
    fn an_overline_goes_under_the_text_and_a_strikethrough_over_it() {
        let row = row_of("\x1b[53;9mab\x1b[0m");

        assert_eq!(
            places(&lines_under_text(&row)),
            [(0, 2, LineKind::Overline)]
        );
        assert_eq!(
            places(&lines_over_text(&row)),
            [(0, 2, LineKind::Strikethrough)]
        );
    }

    #[test]
    fn a_double_underline_leaves_the_single_ones_place_between_its_lines() {
        let single = straight_lines(LineKind::Underline(Underline::Single), LINES, 34);
        let double = straight_lines(LineKind::Underline(Underline::Double), LINES, 34);

        assert_eq!(single, [Some((30, 2)), None]);
        assert_eq!(double, [Some((28, 2)), Some((32, 2))]);
    }

    #[test]
    fn an_underline_a_font_puts_far_down_stays_within_a_quarter_cell_below() {
        let far = LineMetrics {
            underline_position: 90,
            ..LINES
        };

        let single = straight_lines(LineKind::Underline(Underline::Single), far, 34);
        let double = straight_lines(LineKind::Underline(Underline::Double), far, 34);

        assert_eq!(single[0], Some((40, 2)));
        assert_eq!(double[1], Some((40, 2)));
    }

    #[test]
    fn the_part_of_a_line_under_the_cursor_is_split_from_the_rest() {
        let row = row_of("\x1b[4mabcd\x1b[0m");
        let span = lines_under_text(&row)[0];
        let parts = |columns| span.split_by(columns).map(|part| (part.column, part.cells));

        assert_eq!(parts(1..2), [(1, 1), (0, 1), (2, 2)]);
        assert_eq!(parts(6..7), [(4, 0), (0, 4), (4, 0)]);
    }
}
