//! The pane's own width, put back once a program is done with 80 or 132 columns.

use super::Screen;

impl Screen {
    pub(super) fn parse_keeping_width(&mut self, mut output: &[u8]) {
        while let Some(at) = self.width_mode.next_change(output)
            && let Some((through_change, after)) = output.split_at_checked(at + 1)
        {
            self.terminal.vt_write(through_change);
            self.take_own_width();
            output = after;
        }
        self.terminal.vt_write(output);
    }

    /// A resize to the same width would erase the prompt for a shell that hears of none.
    fn take_own_width(&mut self) {
        let size = self.size;
        if self.terminal.cols().is_ok_and(|it| it == size.columns) {
            return;
        }
        let _left_on_error = self.resize_terminal_in_hold(|terminal| {
            terminal.resize(size.columns, size.rows, size.cell_width, size.cell_height)
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::config::TerminalSettings;
    use crate::screen::Screen;
    use crate::screen::tests::screen_of;

    fn after(output: &[&str]) -> Screen {
        let mut screen = screen_of(100, 4, &TerminalSettings::default());
        for part in output {
            screen.write(part.as_bytes());
        }
        screen
    }

    fn width_after(output: &[&str]) -> u16 {
        after(output).terminal.cols().unwrap()
    }

    #[test]
    fn a_program_done_with_132_columns_gives_the_pane_its_own_width_back() {
        assert_eq!(width_after(&["\x1b[?40h\x1b[?3h"]), 132);
        assert_eq!(width_after(&["\x1b[?40h\x1b[?3h", "\x1b[?40l"]), 100);
        assert_eq!(width_after(&["\x1b[?40h\x1b[?3h\x1b[?3l"]), 80);
        assert_eq!(width_after(&["\x1b[?40h\x1b[?3l", "\x1b[?4", "0h"]), 100);
        assert_eq!(width_after(&["\x1b[?40h\x1b[?3h\x1b[?12;40l"]), 100);
    }

    #[test]
    fn what_follows_in_the_same_output_is_laid_out_in_the_panes_own_width() {
        let mut screen = after(&["\x1b[?40h\x1b[?3h\x1b[?40l\x1b[1;120Hx"]);
        let cursor = screen.frame().cursor.unwrap();
        assert_eq!((cursor.column, cursor.row), (99, 0));
    }

    #[test]
    fn a_prompt_stays_where_the_width_was_the_panes_own_already() {
        let mut screen = after(&["\x1b]133;A\x07$ \x1b]133;B\x07typed", "\x1b[?40h"]);
        assert_eq!(screen.frame().rows[0].text.trim_end(), "$ typed");
    }
}
