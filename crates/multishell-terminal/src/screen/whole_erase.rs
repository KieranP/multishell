//! `ESC [ 2 J` brings a pane scrolled up to the bottom, as in Ghostty, whose
//! library erases without it.

use std::sync::LazyLock;

use libghostty_vt::terminal::ScrollViewport;
use memchr::memmem::Finder;

use super::cut_sequence::cut_sequence;
use super::{ESCAPE, Screen};

/// Finds where output erases the whole screen, through any cut in it.
#[derive(Debug, Default)]
pub(super) struct WholeEraseReader {
    /// The end of the output before, where it may be an erase cut short.
    cut: Vec<u8>,
}

const SEQUENCE_START: &[u8] = b"\x1b[";
/// Sought whole, as coloured output starts a sequence every few bytes and ends few so.
static ERASE_END: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"2J"));

/// Past the `?` of the erase that spares protected cells.
fn parameter(after_start: &[u8]) -> &[u8] {
    after_start.strip_prefix(b"?").unwrap_or(after_start)
}

/// Whether `output`, up to an erase's `2`, holds the rest of its sequence.
fn starts_a_whole_erase(output: &[u8]) -> bool {
    let Some(at) = memchr::memrchr(ESCAPE, output) else {
        return false;
    };
    let sequence = output.get(at..).unwrap_or_default();
    sequence
        .strip_prefix(SEQUENCE_START)
        .is_some_and(|rest| parameter(rest).iter().all(|&digit| digit == b'0'))
}

impl WholeEraseReader {
    /// The place of the byte that erases, past which the next call reads on.
    fn next_erase(&mut self, output: &[u8]) -> Option<usize> {
        if self.cut.is_empty() {
            return self.next_erase_in(output);
        }
        let cut = std::mem::take(&mut self.cut);
        let at = self.next_erase_in(&[cut.as_slice(), output].concat())?;
        at.checked_sub(cut.len())
    }

    fn next_erase_in(&mut self, output: &[u8]) -> Option<usize> {
        let erase = ERASE_END
            .find_iter(output)
            .find(|&at| starts_a_whole_erase(output.get(..at).unwrap_or_default()));
        if erase.is_none() {
            self.cut = cut_sequence(output, SEQUENCE_START, parameter).to_vec();
        }
        erase.map(|at| at + 1)
    }
}

impl Screen {
    /// Scrolled before the erase, as a prompt it moves into the scrollback stays out of view.
    pub(super) fn parse_scrolling_to_erases(&mut self, mut output: &[u8]) {
        while let Some(at) = self.whole_erase.next_erase(output)
            && let Some((before, erase_on)) = output.split_at_checked(at)
        {
            self.parse_keeping_blink(before);
            let _in_place_on_error = self.terminal.scroll_viewport(ScrollViewport::Bottom);
            output = erase_on;
        }
        self.parse_keeping_blink(output);
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::terminal::ScrollViewport;

    use crate::config::TerminalSettings;
    use crate::screen::Screen;
    use crate::screen::tests::screen_of;

    fn scrolled_up() -> Screen {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        screen.scroll(ScrollViewport::Top);
        screen
    }

    fn top_row_after(output: &[&str]) -> Option<u32> {
        let mut screen = scrolled_up();
        for part in output {
            screen.write(part.as_bytes());
        }
        screen.top_row_in_view()
    }

    const BOTTOM: Option<u32> = Some(3);
    const WHERE_IT_WAS: Option<u32> = Some(0);

    #[test]
    fn a_program_clearing_the_screen_brings_a_pane_scrolled_up_to_the_bottom() {
        let mut screen = scrolled_up();
        assert_eq!(screen.frame().rows[0].text.trim_end(), "1");

        screen.write(b"\x1b[2J\x1b[Hnew");

        assert_eq!(screen.top_row_in_view(), BOTTOM);
        assert_eq!(screen.frame().rows[0].text.trim_end(), "new");
    }

    #[test]
    fn a_clear_is_known_however_it_is_written() {
        for clear in ["\x1b[2J", "\x1b[02J", "\x1b[?2J", "a\x1b[31mb\x1b[2Jc"] {
            assert_eq!(top_row_after(&[clear]), BOTTOM, "{clear:?}");
        }
    }

    #[test]
    fn a_clear_is_known_through_any_cut_in_the_output() {
        for clear in ["\x1b[2J", "ab\x1b[?2J"] {
            for at in 0..clear.len() {
                let (first, second) = clear.split_at(at);
                assert_eq!(top_row_after(&[first, second]), BOTTOM, "cut at {at}");
            }
        }
        assert_eq!(top_row_after(&["\x1b", "[", "2", "J"]), BOTTOM);
    }

    #[test]
    fn text_and_erases_of_less_than_the_screen_leave_a_pane_where_it_was_scrolled() {
        for output in [
            "2J",
            "[2J",
            "\x1b[J",
            "\x1b[0J",
            "\x1b[1J",
            "\x1b[3m2J",
            "\x1b[2K",
            "\x1b[12J",
            "\x1b[2;2J",
            "\x1b[>2J",
        ] {
            assert_eq!(top_row_after(&[output]), WHERE_IT_WAS, "{output:?}");
        }
        assert_eq!(top_row_after(&["\x1b[2", "K2J"]), WHERE_IT_WAS);
    }

    #[test]
    fn a_clear_of_the_other_screen_leaves_the_first_one_where_it_was_scrolled() {
        let full_screen = "\x1b[?1049h\x1b[2Jvim\x1b[?1049l";
        assert_eq!(top_row_after(&[full_screen]), WHERE_IT_WAS);
        assert_eq!(top_row_after(&[full_screen, "\x1b[2J"]), BOTTOM);
        let clear_then_program = "\x1b[2J\x1b[?1049hvim";
        assert_eq!(top_row_after(&[clear_then_program, "\x1b[?1049l"]), BOTTOM);
    }
}
