//! How a frame row breaks into what the element paints: background spans,
//! text spans each shaped as one line and placed at their column, and the
//! characters this app draws itself.

use libghostty_vt::color::Rgb;
use unicode_segmentation::UnicodeSegmentation;

use super::cell_sprites::is_sprite;
use super::frame::{CellWidth, FrameCursor, FrameCursorShape, FrameRow};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BackgroundSpan {
    pub(crate) column: u16,
    pub(crate) width: u16,
    pub(crate) color: Rgb,
}

/// Cells of one look shaped together. Only narrow ASCII joins a span; any
/// other character is a span of its own, so fallback fonts cannot shift it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextSpan {
    pub(crate) column: u16,
    pub(crate) text: String,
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
            Some(last) if last.color == color && last.column + last.width == column => {
                last.width += 1;
            }
            _ => spans.push(BackgroundSpan {
                column,
                width: 1,
                color,
            }),
        }
    }
    spans
}

/// The cell at `alone_at` is a span of its own, so a block cursor over it
/// can draw it in the cursor's text colour.
pub(crate) fn text_spans(row: &FrameRow, alone_at: Option<u16>) -> Vec<TextSpan> {
    let mut spans: Vec<TextSpan> = Vec::new();
    let mut is_open = false;
    for (index, cell) in row.cells.iter().enumerate() {
        let text = row.cell_text(cell);
        let is_blank = text.is_empty() || text == " ";
        if cell.width == CellWidth::Spacer || is_blank || sprite_character(text).is_some() {
            is_open = false;
            continue;
        }
        let is_alone = alone_at == Some(index as u16);
        let is_grid_safe = !is_alone && cell.width == CellWidth::Narrow && is_single_ascii(text);
        match spans.last_mut() {
            Some(last) if is_open && is_grid_safe && row.cells[last.cell].has_same_look(cell) => {
                last.text.push_str(text);
            }
            _ => spans.push(TextSpan {
                column: index as u16,
                text: text.to_owned(),
                cell: index,
            }),
        }
        is_open = is_grid_safe;
    }
    spans
}

/// The index of each cell whose character this app draws, and the character.
pub(crate) fn sprite_cells(row: &FrameRow) -> impl Iterator<Item = (usize, char)> {
    let cells = if row.text.is_ascii() {
        &[]
    } else {
        row.cells.as_slice()
    };
    cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| Some((index, sprite_character(row.cell_text(cell))?)))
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

/// The cell into `span` of the glyph shaped from byte `index`: a cell holds
/// a whole cluster, so a mark or a cluster's later glyph stays in its cell.
pub(crate) fn glyph_cell(span: &TextSpan, index: usize) -> u16 {
    let clusters_begun = span
        .text
        .grapheme_indices(true)
        .take_while(|(start, _)| *start <= index)
        .count();
    u16::try_from(clusters_begun.saturating_sub(1)).unwrap_or(u16::MAX)
}

fn is_single_ascii(text: &str) -> bool {
    text.len() == 1 && text.is_ascii()
}

/// Where the cursor draws from the grid's top left, and its size, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CursorRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) is_hollow: bool,
}

/// In points. Ghostty draws a bar over the edge between two cells, not inside
/// the second, and an underline where the font has its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CursorLines {
    pub(crate) thickness: f32,
    pub(crate) underline_top: f32,
}

/// An unfocused pane shows a hollow block whatever the shape but the lock, as
/// Ghostty does.
pub(crate) fn cursor_rect(
    cursor: &FrameCursor,
    cell_width: f32,
    cell_height: f32,
    lines: CursorLines,
    is_focused: bool,
) -> CursorRect {
    let cells = if cursor.is_wide { 2.0 } else { 1.0 };
    let x = f32::from(cursor.column) * cell_width;
    let y = f32::from(cursor.row) * cell_height;
    let block = CursorRect {
        x,
        y,
        width: cell_width * cells,
        height: cell_height,
        is_hollow: false,
    };
    if !is_focused && cursor.shape != FrameCursorShape::Lock {
        return CursorRect {
            is_hollow: true,
            ..block
        };
    }
    match cursor.shape {
        FrameCursorShape::Block | FrameCursorShape::Lock => block,
        FrameCursorShape::BlockHollow => CursorRect {
            is_hollow: true,
            ..block
        },
        FrameCursorShape::Bar => CursorRect {
            x: x - lines.thickness,
            width: lines.thickness,
            ..block
        },
        FrameCursorShape::Underline => CursorRect {
            y: y + lines.underline_top,
            height: lines.thickness,
            ..block
        },
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::style::Underline;

    use super::*;
    use crate::terminal::frame::FrameCell;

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
                text: start..row.text.len() as u32,
                foreground: WHITE,
                background: *background,
                bold: *bold,
                italic: false,
                faint: false,
                underline: Underline::None,
                underline_color: None,
                overline: false,
                strikethrough: false,
                width: *width,
                is_selected: false,
            });
        }
        row
    }

    fn narrow(text: &str) -> (&str, CellWidth, Option<Rgb>, bool) {
        (text, CellWidth::Narrow, None, false)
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
        let spans = text_spans(&row, None);
        let placed: Vec<_> = spans
            .iter()
            .map(|span| (span.column, span.text.as_str()))
            .collect();
        assert_eq!(placed, [(0, "ls"), (3, "-"), (4, "x"), (7, "y")]);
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
        let placed: Vec<_> = text_spans(&row, None)
            .iter()
            .map(|span| (span.column, span.text.clone()))
            .collect();
        assert_eq!(
            placed,
            [
                (0, "a".to_owned()),
                (1, "漢".to_owned()),
                (3, "é".to_owned()),
                (4, "b".to_owned())
            ]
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
        let spans = text_spans(&row, None);
        let placed: Vec<_> = spans
            .iter()
            .map(|span| (span.column, span.text.as_str()))
            .collect();

        assert_eq!(placed, [(0, "a"), (2, "b"), (3, "é"), (5, "│\u{301}")]);
        assert_eq!(sprite_cells(&row).collect::<Vec<_>>(), [(1, '─'), (4, '█')]);
    }

    #[test]
    fn each_glyph_of_an_ascii_span_goes_to_its_own_cell() {
        let row = row(&[narrow("l"), narrow("s")]);
        let span = &text_spans(&row, None)[0];
        assert_eq!((glyph_cell(span, 0), glyph_cell(span, 1)), (0, 1));
    }

    #[test]
    fn a_combining_mark_or_a_cluster_of_many_bytes_stays_in_its_one_cell() {
        let row = row(&[narrow("e\u{301}"), narrow("क्षि")]);
        let spans = text_spans(&row, None);
        assert_eq!(glyph_cell(&spans[0], 1), 0);
        assert_eq!(glyph_cell(&spans[1], 9), 0);
    }

    #[test]
    fn the_cell_under_the_cursor_is_a_span_of_its_own() {
        let row = row(&[narrow("a"), narrow("b"), narrow("c")]);
        let placed: Vec<_> = text_spans(&row, Some(1))
            .iter()
            .map(|span| (span.column, span.text.clone()))
            .collect();
        assert_eq!(
            placed,
            [
                (0, "a".to_owned()),
                (1, "b".to_owned()),
                (2, "c".to_owned())
            ]
        );
    }

    fn cursor(shape: FrameCursorShape, is_wide: bool) -> FrameCursor {
        FrameCursor {
            column: 2,
            row: 1,
            shape,
            blinks: false,
            is_wide,
            color: WHITE,
            text_color: RED,
        }
    }

    const LINES: CursorLines = CursorLines {
        thickness: 0.5,
        underline_top: 15.0,
    };

    #[test]
    fn a_focused_bar_straddles_the_cells_edge_and_an_underline_sits_where_the_fonts_does() {
        let bar = cursor_rect(
            &cursor(FrameCursorShape::Bar, false),
            8.0,
            17.0,
            LINES,
            true,
        );
        assert_eq!(
            (bar.x, bar.y, bar.width, bar.height),
            (15.5, 17.0, 0.5, 17.0)
        );
        let under = cursor_rect(
            &cursor(FrameCursorShape::Underline, false),
            8.0,
            17.0,
            LINES,
            true,
        );
        assert_eq!((under.y, under.height), (32.0, 0.5));
    }

    #[test]
    fn an_unfocused_cursor_is_a_hollow_block_two_cells_wide_on_a_wide_character() {
        let rect = cursor_rect(
            &cursor(FrameCursorShape::Bar, true),
            8.0,
            17.0,
            LINES,
            false,
        );
        assert!(rect.is_hollow);
        assert_eq!((rect.width, rect.height), (16.0, 17.0));
    }
}
