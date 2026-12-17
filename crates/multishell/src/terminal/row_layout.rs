//! How a frame row breaks into what the element paints: background spans, text spans each shaped as
//! one line and placed at their column, and the characters this app draws itself.

use libghostty_vt::color::Rgb;
use unicode_segmentation::UnicodeSegmentation;

use super::cell_sprites::is_sprite;
use super::frame::{CellWidth, FrameCursor, FrameCursorShape, FrameRow};
use super::grid_geometry::CellMetrics;
use super::line_metrics::LineMetrics;
use super::row_lines::single_underline_top;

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

/// `window-padding-color = extend`: whether the space above or below a row takes its
/// colours. A row with a cell of no colour, or a Powerline arrow, would smear.
pub(crate) fn is_coloured_throughout(row: &FrameRow) -> bool {
    row.cells.iter().all(|cell| {
        let text = &row.text[cell.text.start as usize..cell.text.end as usize];
        let is_arrow = |character| {
            matches!(
                character,
                '\u{e0b0}'..='\u{e0c8}' | '\u{e0ca}' | '\u{e0cc}'..='\u{e0d2}' | '\u{e0d4}'
            )
        };
        cell.background.is_some() && !text.chars().any(is_arrow)
    })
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

/// How a cursor sits in its cell, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CursorPlace {
    pub(crate) top: f32,
    pub(crate) height: f32,
    pub(crate) thickness: f32,
    /// How far a bar starts before the cell, over the edge between two.
    pub(crate) bar_overhang: f32,
    pub(crate) underline_top: f32,
}

impl CursorPlace {
    /// Ghostty draws an underline cursor where the font has its own.
    pub(crate) fn new(lines: LineMetrics, cell: CellMetrics) -> CursorPlace {
        let cell_height = cell.height_pixels() as i32;
        let spare = cell_height - lines.cursor_height;
        CursorPlace {
            top: cell.points(spare - spare / 2),
            height: cell.points(lines.cursor_height),
            thickness: cell.points(lines.cursor_thickness),
            bar_overhang: cell.points((lines.cursor_thickness + 1) / 2),
            underline_top: cell.points(single_underline_top(lines, cell_height)),
        }
    }
}

/// An unfocused pane shows a hollow block whatever the shape but the lock, as
/// Ghostty does.
pub(crate) fn cursor_rect(
    cursor: &FrameCursor,
    cell: CellMetrics,
    place: CursorPlace,
    is_focused: bool,
) -> CursorRect {
    let cells = if cursor.is_wide { 2.0 } else { 1.0 };
    let x = f32::from(cursor.column) * cell.width;
    let y = f32::from(cursor.row) * cell.height;
    let block = CursorRect {
        x,
        y: y + place.top,
        width: cell.width * cells,
        height: place.height,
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
            x: x - place.bar_overhang,
            width: place.thickness,
            ..block
        },
        FrameCursorShape::Underline => CursorRect {
            y: y + place.underline_top,
            height: place.thickness,
            ..block
        },
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::style::Underline;

    use super::*;
    use crate::terminal::config::MetricAdjustments;
    use crate::terminal::frame::FrameCell;
    use crate::terminal::grid_geometry::FaceMetrics;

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

    fn is_none_mapped(_: &str) -> bool {
        false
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
        let spans = text_spans(&row, None, is_none_mapped);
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
        let placed: Vec<_> = text_spans(&row, None, is_none_mapped)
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
        let spans = text_spans(&row, None, is_none_mapped);
        let placed: Vec<_> = spans
            .iter()
            .map(|span| (span.column, span.text.as_str()))
            .collect();

        assert_eq!(placed, [(0, "a"), (2, "b"), (3, "é"), (5, "│\u{301}")]);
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
        let placed: Vec<_> = text_spans(&row, None, is_mapped)
            .into_iter()
            .map(|span| (span.column, span.text))
            .collect();

        assert_eq!(
            placed,
            [(0, "a"), (1, "0"), (2, "b"), (3, "─")].map(|(column, text)| (column, text.into()))
        );
        assert_eq!(
            sprite_cells(&row, is_mapped).collect::<Vec<_>>(),
            [(4, '█')]
        );
    }

    #[test]
    fn each_glyph_of_an_ascii_span_goes_to_its_own_cell() {
        let row = row(&[narrow("l"), narrow("s")]);
        let span = &text_spans(&row, None, is_none_mapped)[0];
        assert_eq!((glyph_cell(span, 0), glyph_cell(span, 1)), (0, 1));
    }

    #[test]
    fn a_combining_mark_or_a_cluster_of_many_bytes_stays_in_its_one_cell() {
        let row = row(&[narrow("e\u{301}"), narrow("क्षि")]);
        let spans = text_spans(&row, None, is_none_mapped);
        assert_eq!(glyph_cell(&spans[0], 1), 0);
        assert_eq!(glyph_cell(&spans[1], 9), 0);
    }

    #[test]
    fn the_cell_under_the_cursor_is_a_span_of_its_own() {
        let row = row(&[narrow("a"), narrow("b"), narrow("c")]);
        let placed: Vec<_> = text_spans(&row, Some(1), is_none_mapped)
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

    const LINES: LineMetrics = LineMetrics {
        underline_position: 30,
        underline_thickness: 2,
        strikethrough_position: 18,
        strikethrough_thickness: 2,
        overline_position: 0,
        overline_thickness: 2,
        box_thickness: 2,
        cursor_thickness: 1,
        cursor_height: 34,
    };

    fn placed(cursor: FrameCursor, lines: LineMetrics, is_focused: bool) -> CursorRect {
        let face = FaceMetrics {
            advance: 16.0,
            ascent: 26.0,
            descent: 8.0,
        };
        let cell = CellMetrics::new(face, &MetricAdjustments::default(), 2.0);
        cursor_rect(&cursor, cell, CursorPlace::new(lines, cell), is_focused)
    }

    #[test]
    fn a_focused_bar_straddles_the_cells_edge_and_an_underline_sits_where_the_fonts_does() {
        let bar = placed(cursor(FrameCursorShape::Bar, false), LINES, true);
        assert_eq!(
            (bar.x, bar.y, bar.width, bar.height),
            (15.5, 17.0, 0.5, 17.0)
        );
        let under = placed(cursor(FrameCursorShape::Underline, false), LINES, true);
        assert_eq!((under.y, under.height), (32.0, 0.5));
    }

    #[test]
    fn a_thicker_bar_is_half_before_its_cell_and_a_shorter_or_taller_one_stays_centred() {
        let bar = |cursor_thickness, cursor_height| {
            let lines = LineMetrics {
                cursor_thickness,
                cursor_height,
                ..LINES
            };
            let rect = placed(cursor(FrameCursorShape::Bar, false), lines, true);
            (rect.x, rect.y, rect.width, rect.height)
        };
        assert_eq!(bar(4, 24), (15.0, 19.5, 2.0, 12.0));
        assert_eq!(bar(1, 40), (15.5, 15.5, 0.5, 20.0));
    }

    #[test]
    fn an_unfocused_cursor_is_a_hollow_block_two_cells_wide_on_a_wide_character() {
        let rect = placed(cursor(FrameCursorShape::Bar, true), LINES, false);
        assert!(rect.is_hollow);
        assert_eq!((rect.width, rect.height), (16.0, 17.0));
    }
}
