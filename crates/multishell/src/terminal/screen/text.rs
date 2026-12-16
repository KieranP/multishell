//! The pane's text as the engine holds it, for the helper to read.

use libghostty_vt::error::Error;
use libghostty_vt::fmt::{Format, Formatter};
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::selection::Selection;

use super::Screen;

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
}

#[cfg(test)]
mod tests {
    use libghostty_vt::terminal::ScrollViewport;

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
}
