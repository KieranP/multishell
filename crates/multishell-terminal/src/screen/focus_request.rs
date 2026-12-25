//! DEC mode 1004, by which a program asks to hear the pane get and lose the keyboard. Ghostty
//! tells it how things stand each time it asks, the mode set already or not.

use super::Screen;
use multishell_core::shared::mode_changes::ModeChangeReader;

const FOCUS_REPORTS: u16 = 1004;

#[derive(Debug)]
pub(super) struct FocusRequest {
    mode: ModeChangeReader,
    is_unanswered: bool,
}

impl Default for FocusRequest {
    fn default() -> Self {
        FocusRequest {
            mode: ModeChangeReader::of(FOCUS_REPORTS),
            is_unanswered: false,
        }
    }
}

impl FocusRequest {
    pub(super) fn read(&mut self, mut output: &[u8]) {
        while let Some(at) = self.mode.next_change(output)
            && let Some((_, [change, after @ ..])) = output.split_at_checked(at)
        {
            self.is_unanswered = *change == b'h';
            output = after;
        }
    }
}

impl Screen {
    /// Whether the output since the last call asked for focus reports and left them on.
    pub fn take_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.focus_request.is_unanswered)
    }
}

#[cfg(test)]
mod tests {
    use crate::config::TerminalSettings;
    use crate::screen::tests::screen_of;

    fn asks_after(output: &[&str]) -> bool {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        for part in output {
            screen.write(part.as_bytes());
        }
        screen.take_focus_request()
    }

    #[test]
    fn a_program_asks_each_time_it_sets_the_mode_however_it_is_written() {
        let mut screen = screen_of(10, 2, &TerminalSettings::default());
        for ask in [
            "\x1b[?1004h",
            "a\x1b[?1000;1004;1006hb",
            "\x1b[?1004l\x1b[?1004h",
        ] {
            screen.write(ask.as_bytes());
            assert!(screen.take_focus_request(), "{ask:?}");
            assert!(!screen.take_focus_request(), "{ask:?}");
        }
        assert!(asks_after(&["\x1b[?10", "04", "h"]));
    }

    #[test]
    fn a_program_that_turns_them_off_or_sets_another_mode_does_not_ask() {
        assert!(!asks_after(&["\x1b[?1004h\x1b[?1004l"]));
        assert!(!asks_after(&["\x1b[?1000h"]));
        assert!(!asks_after(&["\x1b[1004h"]));
        assert!(!asks_after(&["text"]));
    }
}
