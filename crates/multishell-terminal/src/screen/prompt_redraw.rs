//! A resize erases the prompt, for its shell to draw again at the new width
//! with nothing of the old one left. The frame before stays until it has.

use std::time::{Duration, Instant};

use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::screen::CellSemanticContent;

use super::Screen;
use super::frame_hold::time_left;

/// From the first frame held, however many resizes a drag makes.
const PROMPT_LIMIT: Duration = Duration::from_millis(500);
/// Once the prompt is back, for a shell that draws less after it than before.
const INPUT_LIMIT: Duration = Duration::from_millis(50);

/// How many of the prompt's cells hold text, and how many hold what was typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PromptCells {
    prompt: usize,
    input: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DrawnPrompt {
    cells: PromptCells,
    /// How many prompts have been drawn whole, by their marks.
    completed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Missing {
    Prompt,
    Input,
    /// Only typed text went, so its shell need not draw the prompt.
    InputAlone,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PromptWait {
    missing: Missing,
    input_cells: usize,
    completed_before: usize,
    since: Option<Instant>,
    input_since: Option<Instant>,
}

impl PromptWait {
    /// `earlier`, where the resize erased nothing.
    fn after_resize(
        earlier: Option<PromptWait>,
        before: DrawnPrompt,
        after: PromptCells,
    ) -> Option<PromptWait> {
        let has_erased_prompt = after.prompt < before.cells.prompt;
        let has_erased_input = after.input < before.cells.input;
        if !has_erased_prompt && !has_erased_input {
            return earlier;
        }
        let input_cells = earlier.map_or(0, |wait| wait.input_cells);
        Some(PromptWait {
            missing: match has_erased_prompt {
                true => Missing::Prompt,
                false => Missing::InputAlone,
            },
            input_cells: input_cells.max(before.cells.input),
            completed_before: before.completed,
            since: earlier.and_then(|wait| wait.since),
            input_since: None,
        })
    }

    /// `None` once the prompt is back, a command has taken its place or the
    /// shell has had its time.
    pub(super) fn time_left(
        &mut self,
        drawn: Option<DrawnPrompt>,
        now: Instant,
    ) -> Option<Duration> {
        let drawn = drawn?;
        let since = *self.since.get_or_insert(now);
        let left = time_left(since, PROMPT_LIMIT, now)?;
        if self.missing == Missing::Prompt {
            if drawn.completed == self.completed_before {
                return Some(left);
            }
            self.missing = Missing::Input;
        }
        if drawn.cells.input >= self.input_cells {
            return None;
        }
        if self.missing == Missing::InputAlone {
            return Some(left);
        }
        let input_since = *self.input_since.get_or_insert(now);
        time_left(input_since, INPUT_LIMIT, now).map(|input_left| left.min(input_left))
    }
}

impl Screen {
    /// The frame to keep is the one before, so it is brought up to date first.
    pub(super) fn keeping_prompt_in_view<T>(&mut self, resize: impl FnOnce(&mut Self) -> T) -> T {
        let Some(before) = self.drawn_prompt() else {
            return resize(self);
        };
        self.update_frame();
        let resized = resize(self);
        let after = self.drawn_prompt().map(|it| it.cells).unwrap_or_default();
        let mut shown = self.shown.borrow_mut();
        shown.prompt_wait = PromptWait::after_resize(shown.prompt_wait, before, after);
        resized
    }

    /// `None` away from a prompt.
    pub(super) fn drawn_prompt(&self) -> Option<DrawnPrompt> {
        if !self.terminal.is_cursor_at_prompt().ok()? {
            return None;
        }
        let cursor_row = self.cursor_place()?.y;
        let mut cells = PromptCells::default();
        for y in self.prompt_row(cursor_row)?.. {
            let row = self.prompt_cells_in_row(y);
            cells.prompt += row.prompt;
            cells.input += row.input;
            if y >= cursor_row && row == PromptCells::default() {
                break;
            }
        }
        Some(DrawnPrompt {
            cells,
            completed: self.prompt_marks.completed_prompts(),
        })
    }

    fn prompt_cells_in_row(&self, y: u32) -> PromptCells {
        let mut cells = PromptCells::default();
        for x in 0..self.size.columns {
            match self.text_at(Coordinate { x, y }) {
                Some(CellSemanticContent::Prompt) => cells.prompt += 1,
                Some(CellSemanticContent::Input) => cells.input += 1,
                _ => {}
            }
        }
        cells
    }

    /// What a cell's text is, `None` in a blank one.
    fn text_at(&self, place: Coordinate) -> Option<CellSemanticContent> {
        let cell = self
            .terminal
            .grid_ref(Point::Screen(place))
            .ok()?
            .cell()
            .ok()?;
        match cell.has_text() {
            Ok(true) => cell.semantic_content().ok(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::shared::terminal::TerminalSize;

    use super::super::Screen;
    use crate::config::TerminalSettings;
    use crate::screen::tests::screen_of;

    const PROMPT: &str = "\x1b]133;A;cl=line\x07a prompt of some length $ \x1b]133;B\x07";

    fn at_a_prompt(typed: &str) -> Screen {
        let mut screen = screen_of(40, 6, &TerminalSettings::default());
        screen.write(format!("done\r\n{PROMPT}{typed}").as_bytes());
        screen
    }

    fn widen_or_narrow(screen: &mut Screen, columns: u16) {
        let size = TerminalSize {
            columns,
            ..screen.size()
        };
        screen.resize(size).unwrap();
    }

    fn drawn(screen: &mut Screen) -> Vec<String> {
        let rows = &screen.frame().rows;
        let texts = rows.iter().map(|row| row.text.trim_end().to_owned());
        texts.filter(|text| !text.is_empty()).collect()
    }

    #[test]
    fn a_prompt_the_shell_draws_again_after_a_resize_leaves_none_of_the_old_one_behind() {
        let mut screen = at_a_prompt("ls");
        widen_or_narrow(&mut screen, 20);

        screen.write(format!("\r\x1b[J{PROMPT}ls").as_bytes());

        let text = screen.text(true).unwrap();
        assert_eq!(text.matches("a prompt").count(), 1, "{text:?}");
    }

    #[test]
    fn the_frame_before_a_resize_stays_until_the_shell_has_drawn_its_prompt_again() {
        let mut screen = at_a_prompt("ls");
        let before = drawn(&mut screen);
        assert_eq!(before, ["done", "a prompt of some length $ ls"]);

        widen_or_narrow(&mut screen, 50);

        assert_eq!(drawn(&mut screen), before);
    }
}
