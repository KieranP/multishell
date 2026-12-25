//! Text an input method is composing: laid over the cursor's row as Ghostty
//! lays it, and where the method's own window goes.

use std::ops::Range;
use std::sync::Arc;

use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;
use libghostty_vt::unicode::codepoint_width;

use super::frame::{CellWidth, Frame, FrameCell, FrameRow};

/// Over the cells from the cursor's on, and in its stead, even where the
/// program hid it.
pub fn show_composed(frame: &mut Frame, text: &str, foreground: Rgb) {
    let Some(cursor) = frame.cursor_cell else {
        return;
    };
    if let Some(row) = frame.rows.get_mut(usize::from(cursor.row)) {
        let column = usize::from(cursor.column);
        lay_over(Arc::make_mut(row), column, text, foreground);
        frame.cursor = None;
    }
}

fn lay_over(row: &mut FrameRow, column: usize, text: &str, foreground: Rgb) {
    let (mut column, shown) = fitted(text, column, row.cells.len());
    let mut last_column = None;
    for character in shown.chars() {
        let start = row.text.len() as u32;
        row.text.push(character);
        let end = row.text.len() as u32;
        let width = cells_of(character);
        if width == 0 {
            if let Some(cell) = last_column.and_then(|it: usize| row.cells.get_mut(it)) {
                cell.text.end = end;
            }
            continue;
        }
        let cells = row.cells.iter_mut().skip(column).take(width);
        for (index, cell) in cells.enumerate() {
            *cell = match index {
                0 if width == 1 => composed_cell(start..end, CellWidth::Narrow, foreground),
                0 => composed_cell(start..end, CellWidth::Wide, foreground),
                _ => composed_cell(end..end, CellWidth::Spacer, foreground),
            };
        }
        last_column = Some(column);
        column += width;
    }
}

/// The end of `text` where not all of it fits from `column` on, and the
/// column it starts at, moved left where its first character needs it.
fn fitted(text: &str, column: usize, columns: usize) -> (usize, &str) {
    let room = columns.saturating_sub(column);
    let mut cells = 0;
    let mut start = 0;
    for (index, character) in text.char_indices().rev() {
        cells += cells_of(character);
        start = index;
        if cells > room {
            break;
        }
    }
    let past_the_edge = cells.saturating_sub(room);
    (column.saturating_sub(past_the_edge), &text[start..])
}

fn composed_cell(text: Range<u32>, width: CellWidth, foreground: Rgb) -> FrameCell {
    FrameCell {
        text,
        foreground,
        background: None,
        bold: false,
        italic: false,
        faint: false,
        underline: Underline::Single,
        underline_color: None,
        overline: false,
        strikethrough: false,
        width,
        is_selected: false,
        background_stays_solid: false,
    }
}

fn cells_of(character: char) -> usize {
    usize::from(codepoint_width(character))
}

/// In cells, from the left of the cursor's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidatePlace {
    pub offset: f32,
    pub width: f32,
}

/// Where an input method is told the UTF-16 `range` of `composed` is: all of
/// it, or a caret for an empty range. `room` is the cells past the cursor's.
pub fn candidate_place(composed: &str, range: Range<usize>, room: u16) -> CandidatePlace {
    let room = usize::from(room);
    let (before, width) = match range.is_empty() {
        true => (cells_before(composed, range.start), 0),
        false => (0, composed.chars().map(cells_of).sum()),
    };
    CandidatePlace {
        offset: MIDDLE_OF_A_CELL + before.min(room) as f32,
        width: width.min(room) as f32,
    }
}

/// Ghostty names the middle of the cursor's cell, not its left.
const MIDDLE_OF_A_CELL: f32 = 0.5;

fn cells_before(text: &str, utf16_offset: usize) -> usize {
    let mut units = 0;
    text.chars()
        .take_while(|character| {
            units += character.len_utf16();
            units <= utf16_offset
        })
        .map(cells_of)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgb = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };

    fn row_of(text: &str) -> FrameRow {
        let cells = (0..text.len() as u32)
            .map(|index| FrameCell {
                underline: Underline::None,
                ..composed_cell(index..index + 1, CellWidth::Narrow, WHITE)
            })
            .collect();
        FrameRow {
            text: text.to_owned(),
            cells,
            ..FrameRow::default()
        }
    }

    fn composed_over(text: &str, column: usize, composed: &str) -> Vec<String> {
        let mut row = row_of(text);
        lay_over(&mut row, column, composed, WHITE);
        row.cells
            .iter()
            .map(|cell| row.cell_text(cell).to_owned())
            .collect()
    }

    #[test]
    fn composed_text_covers_its_own_cells_and_leaves_the_rest_of_the_row() {
        assert_eq!(
            composed_over("abcdef", 1, "にx"),
            ["a", "に", "", "x", "e", "f"]
        );
    }

    #[test]
    fn a_mark_composed_after_a_letter_stays_in_the_letters_cell() {
        assert_eq!(composed_over("abc", 0, "e\u{301}u"), ["e\u{301}", "u", "c"]);
        assert_eq!(composed_over("abc", 0, "\u{301}u"), ["u", "b", "c"]);
    }

    #[test]
    fn the_end_of_text_too_long_for_the_row_is_what_shows() {
        assert_eq!(composed_over("abcd", 2, "vwxyz"), ["a", "x", "y", "z"]);
        assert_eq!(composed_over("abcd", 3, "に"), ["a", "b", "に", ""]);
        assert_eq!(composed_over("a", 0, "に"), ["に"]);
    }

    #[test]
    fn a_caret_is_told_by_cells_where_the_input_method_counts_in_utf16() {
        let offset = |at: usize| candidate_place("a\u{20000}に", at..at, 20).offset;
        assert_eq!([0, 1, 3, 4].map(offset), [0.5, 1.5, 3.5, 5.5]);
    }

    #[test]
    fn an_input_method_is_told_of_no_place_past_the_panes_edge() {
        let whole = candidate_place("にほん", 0..3, 4);
        let caret = candidate_place("にほん", 3..3, 4);
        assert_eq!((whole.offset, whole.width), (0.5, 4.0));
        assert_eq!((caret.offset, caret.width), (4.5, 0.0));
    }
}
