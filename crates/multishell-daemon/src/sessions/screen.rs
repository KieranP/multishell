//! A session's terminal as the daemon keeps it: the truth an attaching app is
//! given, and what answers the program's queries whatever the app is doing.

use std::mem;

use libghostty_vt::Terminal;
use libghostty_vt::effect;
use libghostty_vt::error::Error;
use libghostty_vt::fmt::{Extras, Format, Formatter};
use libghostty_vt::report::SizeReportSize;

use crate::protocol::TerminalSize;

/// What libghostty asks of its host while it parses, gathered for the session.
struct Answers {
    /// Replies to the program's queries, bound for the pty.
    replies: Vec<u8>,
    size: SizeReportSize,
}

impl effect::OnPtyWrite for Answers {
    fn on_pty_write(&mut self, _terminal: &Terminal<'_>, data: &[u8]) {
        self.replies.extend_from_slice(data);
    }
}

impl effect::OnSize for Answers {
    fn on_size(&mut self, _terminal: &Terminal<'_>) -> Option<SizeReportSize> {
        Some(self.size)
    }
}

pub(super) struct Screen {
    terminal: Terminal<'static>,
    size: TerminalSize,
}

impl Screen {
    pub(super) fn new(size: TerminalSize) -> Result<Screen, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal
            .register_effects(Answers {
                replies: Vec::new(),
                size: report_size(size),
            })?
            .with_on_pty_write()?
            .with_on_size()?;
        let mut screen = Screen { terminal, size };
        screen.resize(size)?;
        Ok(screen)
    }

    pub(super) fn size(&self) -> TerminalSize {
        self.size
    }

    /// Parses the program's output; returns what it asked to be answered.
    pub(super) fn write(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.terminal.vt_write(bytes);
        mem::take(&mut self.answers().replies)
    }

    pub(super) fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.terminal
            .resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        self.answers().size = report_size(size);
        self.size = size;
        Ok(())
    }

    /// History and screen as VT text a fresh terminal replays to match. The
    /// palette is left out: every entry would override the app's theme.
    pub(super) fn snapshot(&self) -> Result<Vec<u8>, Error> {
        let mut formatter = Formatter::new(&self.terminal)?;
        formatter
            .set_format(Format::Vt)?
            .set_trim(false)?
            .set_unwrap(false)?
            .set_extras(Extras::ALL.difference(Extras::PALETTE))?;
        Ok(formatter.format_alloc(None)?.to_vec())
    }

    fn answers(&mut self) -> &mut Answers {
        self.terminal
            .effect_handler_mut::<Answers>()
            .expect("the answers are registered when the screen is made")
    }
}

fn report_size(size: TerminalSize) -> SizeReportSize {
    SizeReportSize {
        rows: size.rows,
        columns: size.columns,
        cell_width: size.cell_width,
        cell_height: size.cell_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(columns: u16, rows: u16) -> TerminalSize {
        TerminalSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        }
    }

    fn plain_text(terminal: &Terminal<'_>) -> String {
        let mut formatter = Formatter::new(terminal).unwrap();
        formatter.set_format(Format::Plain).unwrap();
        String::from_utf8(formatter.format_alloc(None).unwrap().to_vec()).unwrap()
    }

    fn restored(snapshot: &[u8], size: TerminalSize) -> Terminal<'static> {
        let mut terminal = Terminal::new(size.columns, size.rows).unwrap();
        terminal.vt_write(snapshot);
        terminal
    }

    #[test]
    fn a_snapshot_restores_the_history_screen_and_cursor_into_a_fresh_terminal() {
        let size = size(20, 4);
        let mut screen = Screen::new(size).unwrap();
        for line in 1..=9 {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
        screen.write(b"\x1b[1;31mred\x1b[0m $ ");
        let terminal = restored(&screen.snapshot().unwrap(), size);
        assert_eq!(plain_text(&terminal), plain_text(&screen.terminal));
        assert!(plain_text(&terminal).starts_with("line 1\n"));
        assert_eq!(
            (terminal.cursor_x().unwrap(), terminal.cursor_y().unwrap()),
            (
                screen.terminal.cursor_x().unwrap(),
                screen.terminal.cursor_y().unwrap()
            )
        );
    }

    #[test]
    fn a_cursor_position_query_is_answered_for_the_pty() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.write(b"ab");
        assert_eq!(screen.write(b"\x1b[6n"), b"\x1b[1;3R");
    }

    #[test]
    fn a_resize_reaches_the_size_a_program_is_told() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.resize(size(30, 10)).unwrap();
        assert_eq!(screen.write(b"\x1b[18t"), b"\x1b[8;10;30t");
    }
}
