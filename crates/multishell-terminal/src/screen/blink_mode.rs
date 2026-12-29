//! DEC mode 12, by which a program turns the cursor's blink on and off with no
//! way back to the user's own. Ghostty passes over it where they set one.

use libghostty_vt::mode::Mode;

use super::Screen;

pub(super) const CURSOR_BLINK: u16 = 12;

impl Screen {
    /// The mode is put back as it was after each change to it, as the library
    /// takes every one and tells no one.
    pub(super) fn parse_keeping_blink(&mut self, mut output: &[u8]) {
        while self.settings.cursor_blinks.is_some()
            && let Some((through_change, after)) = self.blink_mode.split_after_change(output)
            && let Some((change, before)) = through_change.split_last()
        {
            self.parse_keeping_width(before);
            let blinks = self.is_mode_on(Mode::CURSOR_BLINKING);
            self.parse_keeping_width(&[*change]);
            let _changed_on_error = self.terminal.set_mode(Mode::CURSOR_BLINKING, blinks);
            output = after;
        }
        self.parse_keeping_width(output);
    }
}

#[cfg(test)]
mod tests {
    use super::Screen;
    use crate::config::TerminalSettings;
    use crate::screen::tests::{reattached, screen_of};

    fn has_blinking_cursor(screen: &mut Screen) -> bool {
        screen.frame().cursor.is_some_and(|cursor| cursor.blinks)
    }

    fn blinks_after(cursor_blinks: Option<bool>, output: &[&str]) -> bool {
        let settings = TerminalSettings {
            cursor_blinks,
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(10, 2, &settings);
        for part in output {
            screen.write(part.as_bytes());
        }
        has_blinking_cursor(&mut screen)
    }

    #[test]
    fn a_program_turning_the_blink_off_or_on_by_mode_12_leaves_it_as_the_user_set_it() {
        assert!(blinks_after(Some(true), &["\x1b[?12l"]));
        assert!(blinks_after(Some(true), &["a\x1b[?12l\x1b[?25h$ "]));
        assert!(blinks_after(Some(true), &["\x1b[?7;12l"]));
        assert!(!blinks_after(Some(false), &["\x1b[?12;25h"]));
    }

    #[test]
    fn mode_12_is_passed_over_in_output_that_comes_in_pieces() {
        let bytes = ["\x1b", "[", "?", "1", "2", "l"];
        assert!(blinks_after(Some(true), &bytes));
        assert!(blinks_after(Some(true), &["\x1b[?12", "l\x1b[?1", "2l"]));
    }

    #[test]
    fn a_cursor_style_a_program_picks_still_says_whether_it_blinks() {
        assert!(!blinks_after(Some(true), &["\x1b[2 q\x1b[?12h"]));
        assert!(blinks_after(Some(true), &["\x1b[2 q\x1b[?12l\x1b[0 q"]));
        assert!(blinks_after(Some(false), &["\x1b[?12l\x1b[1 q\x1b[?12l"]));
    }

    #[test]
    fn a_pane_that_reattaches_blinks_as_the_user_set_it_whatever_mode_12_the_daemon_kept() {
        let mut daemons = screen_of(10, 2, &TerminalSettings::default());
        daemons.terminal.vt_write(b"\x1b[?12l");
        let size = daemons.size();

        assert!(has_blinking_cursor(&mut reattached(&mut daemons, size)));
    }

    #[test]
    fn mode_12_counts_where_the_blink_is_left_to_programs() {
        assert!(blinks_after(None, &["\x1b[?12h"]));
        assert!(!blinks_after(None, &["\x1b[?12h\x1b[?12l"]));
    }
}
