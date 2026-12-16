//! The pane's text as the engine holds it, to read or to put in a file.

use libghostty_vt::error::Error;
use libghostty_vt::fmt::{Format, Formatter};
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::selection::Selection;

use super::Screen;
use crate::terminal::config::WrittenPart;

impl Screen {
    /// The live screen, not the viewport a scroll moves, or every line kept;
    /// soft wraps are joined.
    pub(crate) fn text(&self, including_scrollback: bool) -> Result<String, Error> {
        let mut formatter = Formatter::new(&self.terminal)?;
        formatter
            .set_format(Format::Plain)?
            .set_unwrap(true)?
            .set_trim(true)?;
        if !including_scrollback {
            let top_left = Coordinate { x: 0, y: 0 };
            let bottom_right = Coordinate {
                x: self.size.columns.saturating_sub(1),
                y: u32::from(self.size.rows.saturating_sub(1)),
            };
            let start = self.terminal.grid_ref(Point::Active(top_left))?;
            let end = self.terminal.grid_ref(Point::Active(bottom_right))?;
            let screen = Selection::new(&self.terminal, start, end, false);
            formatter.set_selection(Some(screen))?;
        }
        let bytes = formatter.format_alloc(None)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// What Ghostty's `write_screen_file` and its kin write. `None` where
    /// there is no selection, or no scrollback.
    pub(crate) fn written(
        &self,
        part: WrittenPart,
        format: Format,
    ) -> Result<Option<Vec<u8>>, Error> {
        let rows = match part {
            WrittenPart::Everything => self.terminal.total_rows()?,
            WrittenPart::Scrollback if self.is_alternate_screen() => return Ok(None),
            WrittenPart::Scrollback => self.terminal.scrollback_rows()?,
            WrittenPart::Selection => {
                let selection = self.terminal.selection()?;
                return selection
                    .map(|it| self.formatted(it, format, false))
                    .transpose();
            }
        };
        let Some(last_row) = rows.checked_sub(1) else {
            return Ok(None);
        };
        let start = Coordinate { x: 0, y: 0 };
        let end = Coordinate {
            x: self.size.columns.saturating_sub(1),
            y: u32::try_from(last_row).unwrap_or(u32::MAX),
        };
        let start = self.terminal.grid_ref(Point::Screen(start))?;
        let end = self.terminal.grid_ref(Point::Screen(end))?;
        let rows = Selection::new(&self.terminal, start, end, false);
        self.formatted(rows, format, false).map(Some)
    }

    /// Soft wraps joined.
    pub(super) fn formatted(
        &self,
        selection: Selection<'_>,
        format: Format,
        trims: bool,
    ) -> Result<Vec<u8>, Error> {
        let mut formatter = Formatter::new(&self.terminal)?;
        formatter
            .set_format(format)?
            .set_unwrap(true)?
            .set_trim(trims)?
            .set_selection(Some(selection))?;
        Ok(formatter.format_alloc(None)?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::terminal::ScrollViewport;

    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;

    #[test]
    fn the_live_screen_is_read_wherever_the_pane_is_scrolled_and_the_scrollback_if_asked() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"1\r\n2\r\n3\r\n4\r\n5");
        screen.scroll(ScrollViewport::Top);

        assert_eq!(screen.text(false).unwrap(), "3\n4\n5");
        assert_eq!(screen.text(true).unwrap(), "1\n2\n3\n4\n5");
    }

    #[test]
    fn a_wrapped_line_reads_as_one_and_a_blank_screen_as_nothing() {
        let mut screen = screen_of(5, 3, &TerminalSettings::default());
        assert_eq!(screen.text(false).unwrap().trim(), "");
        screen.write(b"abcdefgh");
        assert_eq!(screen.text(false).unwrap().trim_end(), "abcdefgh");
    }

    fn written(screen: &Screen, part: WrittenPart) -> Option<String> {
        let written = screen.written(part, Format::Plain).unwrap()?;
        Some(String::from_utf8(written).unwrap())
    }

    #[test]
    fn a_written_screen_has_the_scrollback_and_a_written_scrollback_not_the_screen() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"1\r\n2\r\n3\r\n4\r\n5");
        let everything = written(&screen, WrittenPart::Everything).unwrap();
        assert_eq!(everything.trim_end(), "1\n2\n3\n4\n5");
        let scrollback = written(&screen, WrittenPart::Scrollback).unwrap();
        assert_eq!(scrollback.trim_end(), "1\n2");
    }

    #[test]
    fn nothing_is_written_for_no_selection_or_a_screen_with_no_scrollback() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        assert_eq!(written(&screen, WrittenPart::Scrollback), None);
        assert_eq!(written(&screen, WrittenPart::Selection), None);
        screen.write(b"\x1b[?1049h1\r\n2\r\n3\r\n4");
        assert_eq!(written(&screen, WrittenPart::Scrollback), None);
    }
}
