use std::cmp::Ordering;

use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::screen::{CellSemanticContent, CellWide, Row, RowSemanticPrompt};

use super::{GridPoint, Screen};
use crate::terminal::prompt_marks::PromptClicks;

impl Screen {
    /// What moves a shell's cursor to a click just let go at its prompt, by
    /// the rules of Ghostty's `maybePromptClick`. `None` for any other click.
    pub(crate) fn prompt_click(&self, point: GridPoint) -> Option<Vec<u8>> {
        let clicks = self.prompt_marks.clicks();
        let is_plain_click = self.gesture.click_count(&self.terminal).ok()? > 0
            && !self.gesture.dragged(&self.terminal).ok()?
            && self.terminal.selection().ok()?.is_none();
        if clicks == PromptClicks::Unsupported
            || !self.settings.cursor_click_to_move
            || !is_plain_click
            || !self.terminal.is_cursor_at_prompt().ok()?
        {
            return None;
        }
        let clicked = self.screen_place(self.terminal.grid_ref(point.viewport()).ok()?)?;
        let cursor = self.cursor_place()?;
        let prompt_row = self.prompt_row(cursor.y)?;
        if clicked.y < prompt_row {
            return None;
        }
        let column = point.column + 1;
        match clicks {
            PromptClicks::Unsupported => None,
            PromptClicks::ByCell => {
                let row = point.row + 1;
                Some(format!("\x1b[<0;{column};{row}M").into_bytes())
            }
            PromptClicks::ByCellFromPrompt => {
                let row = clicked.y - prompt_row + 1;
                Some(format!("\x1b[<0;{column};{row}M").into_bytes())
            }
            PromptClicks::ByArrows => Some(self.arrows_to(cursor, clicked)),
        }
    }

    fn arrows_to(&self, cursor: Coordinate, clicked: Coordinate) -> Vec<u8> {
        if !self.prompt_marks.is_taking_command() && !self.is_typed(cursor) {
            return Vec::new();
        }
        let clicked = match self.is_second_half(clicked) {
            true => Coordinate {
                x: clicked.x.saturating_sub(1),
                ..clicked
            },
            false => clicked,
        };
        let is_application = self.has_application_cursor_keys();
        let (count, arrow): (usize, &[u8]) = match (clicked.y, clicked.x).cmp(&(cursor.y, cursor.x))
        {
            Ordering::Equal => return Vec::new(),
            Ordering::Greater if is_application => (self.steps_right(cursor, clicked), b"\x1bOC"),
            Ordering::Greater => (self.steps_right(cursor, clicked), b"\x1b[C"),
            Ordering::Less if is_application => (self.steps_left(cursor, clicked), b"\x1bOD"),
            Ordering::Less => (self.steps_left(cursor, clicked), b"\x1b[D"),
        };
        arrow.repeat(count)
    }

    /// One for each typed character passed, rows a long command wrapped onto
    /// included; the shell skips what it printed itself.
    fn steps_right(&self, cursor: Coordinate, clicked: Coordinate) -> usize {
        let mut steps = 0;
        for y in cursor.y..=clicked.y {
            let is_cursor_row = y == cursor.y;
            if !is_cursor_row && !self.continues_prompt(y) {
                break;
            }
            let start = if is_cursor_row { cursor.x + 1 } else { 0 };
            for x in start..self.size.columns {
                let place = Coordinate { x, y };
                if !self.is_typed(place) || self.is_second_half(place) {
                    continue;
                }
                steps += 1;
                if place == clicked {
                    return steps;
                }
            }
            if !self
                .row(y)
                .is_some_and(|row| row.is_wrapped().unwrap_or(false))
            {
                // Past the last character is where the next one is typed.
                return steps + usize::from(self.is_typed(cursor));
            }
        }
        steps
    }

    fn steps_left(&self, cursor: Coordinate, clicked: Coordinate) -> usize {
        let mut steps = 0;
        for y in (clicked.y..=cursor.y).rev() {
            let end = if y == cursor.y {
                cursor.x
            } else {
                self.size.columns
            };
            for x in (0..end).rev() {
                let place = Coordinate { x, y };
                if !self.is_typed(place) || self.is_second_half(place) {
                    continue;
                }
                steps += 1;
                if place == clicked {
                    return steps;
                }
            }
            let goes_on_above = self
                .row(y)
                .is_some_and(|row| row.is_wrap_continuation().unwrap_or(false));
            if !goes_on_above {
                break;
            }
        }
        steps
    }

    fn cursor_place(&self) -> Option<Coordinate> {
        let active = Coordinate {
            x: self.terminal.cursor_x().ok()?,
            y: u32::from(self.terminal.cursor_y().ok()?),
        };
        self.screen_place(self.terminal.grid_ref(Point::Active(active)).ok()?)
    }

    /// The first row of the prompt the cursor is at.
    fn prompt_row(&self, cursor_row: u32) -> Option<u32> {
        (0..=cursor_row).rev().find(|y| {
            let mark = self.row(*y).and_then(|row| row.semantic_prompt().ok());
            mark == Some(RowSemanticPrompt::Prompt)
        })
    }

    fn continues_prompt(&self, y: u32) -> bool {
        let mark = self.row(y).and_then(|row| row.semantic_prompt().ok());
        mark == Some(RowSemanticPrompt::Continuation)
    }

    fn row(&self, y: u32) -> Option<Row> {
        let first = Point::Screen(Coordinate { x: 0, y });
        self.terminal.grid_ref(first).ok()?.row().ok()
    }

    fn is_typed(&self, place: Coordinate) -> bool {
        let cell = self.terminal.grid_ref(Point::Screen(place));
        let content = cell.and_then(|cell| cell.cell()?.semantic_content());
        matches!(content, Ok(CellSemanticContent::Input))
    }

    fn is_second_half(&self, place: Coordinate) -> bool {
        let cell = self.terminal.grid_ref(Point::Screen(place));
        let width = cell.and_then(|cell| cell.cell()?.wide());
        matches!(width, Ok(CellWide::SpacerTail))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;

    const PROMPT: &str = "\x1b]133;A;cl=line\x07$ \x1b]133;B\x07";

    fn keys_for_click(output: &str, column: u16, row: u16) -> String {
        let mut screen = screen_of(10, 5, &TerminalSettings::default());
        screen.write(output.as_bytes());
        let point = GridPoint {
            column,
            row,
            x: f64::from(column) * 8.0 + 4.0,
            y: f64::from(row) * 16.0 + 8.0,
        };
        screen.selection_press(point, false);
        screen.selection_release(point);
        String::from_utf8(screen.prompt_click(point).unwrap_or_default()).unwrap()
    }

    #[test]
    fn a_command_wrapped_onto_the_next_row_is_crossed_both_ways() {
        let wrapped = format!("{PROMPT}abcdefghij");
        assert_eq!(keys_for_click(&wrapped, 2, 0), "\x1b[D".repeat(10));
        let from_its_start = format!("{wrapped}\x1b[1;3H");
        assert_eq!(keys_for_click(&from_its_start, 1, 1), "\x1b[C".repeat(9));
    }

    #[test]
    fn a_click_on_another_line_of_a_command_stops_at_the_line_the_cursor_is_on() {
        let two_lines = format!("{PROMPT}one\r\n\x1b]133;P;k=s\x07> \x1b]133;B\x07two");
        assert_eq!(keys_for_click(&two_lines, 2, 0), "\x1b[D".repeat(3));
    }

    #[test]
    fn either_half_of_a_wide_character_is_that_character() {
        let typed = format!("{PROMPT}a漢b");
        assert_eq!(keys_for_click(&typed, 3, 0), "\x1b[D".repeat(2));
        assert_eq!(keys_for_click(&typed, 4, 0), "\x1b[D".repeat(2));
    }

    #[test]
    fn a_click_above_the_prompt_is_not_one_at_it() {
        let after_output = format!("done\r\n{PROMPT}abc");
        assert_eq!(keys_for_click(&after_output, 2, 0), "");
        assert_eq!(keys_for_click(&after_output, 2, 1), "\x1b[D".repeat(3));
    }
}
