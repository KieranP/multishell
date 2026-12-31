//! How a frame row breaks into what the element paints: background spans, text spans each shaped as
//! one line and placed at their column, and the characters this app draws itself.

use std::ops::Range;

use libghostty_vt::color::Rgb;

use super::cell_sprites::is_sprite;
use super::frame::{CellWidth, FrameRow};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BackgroundSpan {
    pub(crate) column: u16,
    pub(crate) width: u16,
    pub(crate) color: Rgb,
    stays_solid: bool,
}

impl BackgroundSpan {
    pub(crate) fn opacity(&self, cell_background_opacity: f32) -> f32 {
        match self.stays_solid {
            true => 1.0,
            false => cell_background_opacity,
        }
    }
}

/// Cells of one look shaped together. Only narrow ASCII joins a span; any
/// other character is a span of its own, so fallback fonts cannot shift it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextSpan {
    pub(crate) column: u16,
    /// Where it sits in its row's text.
    pub(crate) text: Range<u32>,
    /// The cell whose look the span takes.
    pub(crate) cell: usize,
}

pub(crate) fn background_spans(row: &FrameRow) -> Vec<BackgroundSpan> {
    let mut spans: Vec<BackgroundSpan> = Vec::new();
    for (column, cell) in row.cells.iter().enumerate() {
        let Some(color) = cell.background else {
            continue;
        };
        let column = column as u16;
        match spans.last_mut() {
            Some(last)
                if last.color == color
                    && last.stays_solid == cell.background_stays_solid
                    && last.column + last.width == column =>
            {
                last.width += 1;
            }
            _ => spans.push(BackgroundSpan {
                column,
                width: 1,
                color,
                stays_solid: cell.background_stays_solid,
            }),
        }
    }
    spans
}

/// The cell at `alone_at` is a span of its own, so a ligature comes apart
/// under the cursor. So is each character `is_mapped` gives another font.
pub(crate) fn text_spans(
    row: &FrameRow,
    alone_at: Option<u16>,
    is_mapped: impl Fn(&str) -> bool,
) -> Vec<TextSpan> {
    let mut spans: Vec<TextSpan> = Vec::new();
    let mut is_open = false;
    for (index, cell) in row.cells.iter().enumerate() {
        let text = row.cell_text(cell);
        let is_blank = text.is_empty() || text == " ";
        let is_mapped = !is_blank && is_mapped(text);
        let is_sprite = !is_mapped && sprite_character(text).is_some();
        if cell.width == CellWidth::Spacer || is_blank || is_sprite {
            is_open = false;
            continue;
        }
        let is_alone = is_mapped || alone_at == Some(index as u16);
        let is_grid_safe = !is_alone && cell.width == CellWidth::Narrow && is_single_ascii(text);
        match spans.last_mut() {
            Some(last)
                if is_open
                    && is_grid_safe
                    && last.text.end == cell.text.start
                    && !is_ligature_apart(row.text_in(&last.text), text)
                    && row
                        .cells
                        .get(last.cell)
                        .is_some_and(|it| it.has_same_look(cell)) =>
            {
                last.text.end = cell.text.end;
            }
            _ => spans.push(TextSpan {
                column: index as u16,
                text: cell.text.clone(),
                cell: index,
            }),
        }
        is_open = is_grid_safe;
    }
    spans
}

/// The index of each cell whose character this app draws, and the character.
pub(crate) fn sprite_cells(
    row: &FrameRow,
    is_mapped: impl Fn(&str) -> bool,
) -> impl Iterator<Item = (usize, char)> {
    let cells = if row.text.is_ascii() {
        &[]
    } else {
        row.cells.as_slice()
    };
    cells.iter().enumerate().filter_map(move |(index, cell)| {
        let text = row.cell_text(cell);
        let character = sprite_character(text)?;
        (!is_mapped(text)).then_some((index, character))
    })
}

/// `text` as one character this app draws. One joined by a mark is left to
/// the font.
fn sprite_character(text: &str) -> Option<char> {
    if text.is_ascii() {
        return None;
    }
    let mut characters = text.chars();
    let character = characters.next().filter(|it| is_sprite(*it))?;
    characters.next().is_none().then_some(character)
}

/// Whether a span's text is one cell's, as a character not ASCII has a span of its own.
pub(crate) fn is_one_cell(text: &str) -> bool {
    text.len() == 1 || !text.is_ascii()
}

/// The cell into a span of `text` of a glyph, by the byte it was shaped from: all the glyphs of
/// a character not ASCII stay in its one cell.
pub(crate) fn glyph_cells(text: &str) -> impl Fn(usize) -> u16 + use<> {
    let is_one_cell = is_one_cell(text);
    move |index| match is_one_cell {
        true => 0,
        false => u16::try_from(index).unwrap_or(u16::MAX),
    }
}

/// Fonts such as Fira Code join these pairs, which reads wrong in cells; Ghostty parts them too.
fn is_ligature_apart(before: &str, next: &str) -> bool {
    (before.ends_with('f') && matches!(next, "i" | "l")) || (before.ends_with('s') && next == "t")
}

fn is_single_ascii(text: &str) -> bool {
    text.len() == 1 && text.is_ascii()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::FrameCell;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const WHITE: Rgb = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };

    fn row(cells: &[(&str, CellWidth, Option<Rgb>, bool)]) -> FrameRow {
        let mut row = FrameRow::default();
        for (text, width, background, bold) in cells {
            let start = row.text.len() as u32;
            row.text.push_str(text);
            row.cells.push(FrameCell {
                background: *background,
                bold: *bold,
                ..FrameCell::plain(start..row.text.len() as u32, *width, WHITE)
            });
        }
        row
    }

    fn narrow(text: &str) -> (&str, CellWidth, Option<Rgb>, bool) {
        (text, CellWidth::Narrow, None, false)
    }

    fn is_none_mapped(_: &str) -> bool {
        false
    }

    fn placed_text(
        row: &FrameRow,
        alone_at: Option<u16>,
        is_mapped: impl Fn(&str) -> bool,
    ) -> Vec<(u16, &str)> {
        text_spans(row, alone_at, is_mapped)
            .into_iter()
            .map(|span| (span.column, row.text_in(&span.text)))
            .collect()
    }

    #[test]
    fn text_laid_over_a_cell_is_a_span_apart_from_the_cells_beside_it() {
        let mut row = row(&[narrow("a"), narrow("b"), narrow("c")]);
        row.text.push('x');
        row.cells[1].text = 3..4;

        assert_eq!(
            placed_text(&row, None, is_none_mapped),
            [(0, "a"), (1, "x"), (2, "c")]
        );
    }

    #[test]
    fn letters_a_font_may_join_as_fi_fl_or_st_are_shaped_apart() {
        let row = row(&"fifl st ft"
            .chars()
            .map(|it| it.to_string())
            .collect::<Vec<_>>()
            .iter()
            .map(|it| narrow(it))
            .collect::<Vec<_>>());

        assert_eq!(
            placed_text(&row, None, is_none_mapped),
            [(0, "f"), (1, "if"), (3, "l"), (5, "s"), (6, "t"), (8, "ft")]
        );
    }

    #[test]
    fn neighbouring_cells_of_one_background_paint_as_one_span() {
        let row = row(&[
            ("a", CellWidth::Narrow, Some(RED), false),
            ("b", CellWidth::Narrow, Some(RED), false),
            narrow("c"),
            ("d", CellWidth::Narrow, Some(RED), false),
        ]);
        let spans = background_spans(&row);
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].column, spans[0].width), (0, 2));
        assert_eq!(spans[1].column, 3);
    }

    #[test]
    fn a_background_that_stays_solid_is_a_span_of_its_own_and_is_not_faded() {
        let red = |text| (text, CellWidth::Narrow, Some(RED), false);
        let mut row = row(&[red("a"), red("b"), red("c")]);
        row.cells[1].background_stays_solid = true;

        let faded: Vec<_> = background_spans(&row)
            .iter()
            .map(|span| (span.column, span.width, span.opacity(0.5)))
            .collect();

        assert_eq!(faded, [(0, 1, 0.5), (1, 1, 1.0), (2, 1, 0.5)]);
    }

    #[test]
    fn a_text_span_breaks_at_a_blank_and_where_the_look_changes() {
        let row = row(&[
            narrow("l"),
            narrow("s"),
            narrow(" "),
            narrow("-"),
            ("x", CellWidth::Narrow, None, true),
            narrow(""),
            narrow(""),
            narrow("y"),
        ]);
        assert_eq!(
            placed_text(&row, None, is_none_mapped),
            [(0, "ls"), (3, "-"), (4, "x"), (7, "y")]
        );
    }

    #[test]
    fn a_wide_or_non_ascii_character_is_placed_at_its_own_column() {
        let row = row(&[
            narrow("a"),
            ("漢", CellWidth::Wide, None, false),
            ("", CellWidth::Spacer, None, false),
            narrow("é"),
            narrow("b"),
        ]);
        assert_eq!(
            placed_text(&row, None, is_none_mapped),
            [(0, "a"), (1, "漢"), (3, "é"), (4, "b")]
        );
    }

    #[test]
    fn a_character_this_app_draws_is_left_out_of_the_text_and_listed_by_its_cell() {
        let row = row(&[
            narrow("a"),
            narrow("─"),
            narrow("b"),
            narrow("é"),
            narrow("█"),
            narrow("│\u{301}"),
        ]);

        assert_eq!(
            placed_text(&row, None, is_none_mapped),
            [(0, "a"), (2, "b"), (3, "é"), (5, "│\u{301}")]
        );
        assert_eq!(
            sprite_cells(&row, is_none_mapped).collect::<Vec<_>>(),
            [(1, '─'), (4, '█')]
        );
    }

    #[test]
    fn a_character_mapped_to_another_font_is_a_span_of_its_own_and_not_drawn_by_the_app() {
        let row = row(&[
            narrow("a"),
            narrow("0"),
            narrow("b"),
            narrow("─"),
            narrow("█"),
        ]);
        let is_mapped = |text: &str| ["0", "─"].contains(&text);

        assert_eq!(
            placed_text(&row, None, is_mapped),
            [(0, "a"), (1, "0"), (2, "b"), (3, "─")]
        );
        assert_eq!(
            sprite_cells(&row, is_mapped).collect::<Vec<_>>(),
            [(4, '█')]
        );
    }

    #[test]
    fn each_glyph_of_an_ascii_span_goes_to_its_own_cell() {
        let cell_of = glyph_cells("ls");
        assert_eq!((cell_of(0), cell_of(1)), (0, 1));
    }

    #[test]
    fn a_combining_mark_or_a_cluster_of_many_bytes_stays_in_its_one_cell() {
        assert_eq!(glyph_cells("e\u{301}")(1), 0);
        assert_eq!(glyph_cells("क्षि")(9), 0);
    }

    #[test]
    fn the_cell_under_the_cursor_is_a_span_of_its_own() {
        let row = row(&[narrow("a"), narrow("b"), narrow("c")]);
        assert_eq!(
            placed_text(&row, Some(1), is_none_mapped),
            [(0, "a"), (1, "b"), (2, "c")]
        );
    }
}
