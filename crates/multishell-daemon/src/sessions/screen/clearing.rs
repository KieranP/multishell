//! Ghostty's `clear_screen` and `reset` keybinds as VT the session writes
//! into its own terminal and streams to each app, so every copy agrees.

use libghostty_vt::screen::Screen as ActiveScreen;

use super::Screen;

/// Ghostty's full reset, which `ESC c` runs.
pub(in crate::sessions) const RESET: &[u8] = b"\x1bc";

/// Form feed, which a shell at its prompt answers by drawing it again.
pub(in crate::sessions) const FORM_FEED: u8 = 0x0c;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sessions) struct Clearing {
    pub(in crate::sessions) output: Vec<u8>,
    pub(in crate::sessions) asks_for_prompt: bool,
}

impl Screen {
    /// `None` on the other screen, whose program keeps its own idea of
    /// where the cursor is, as Ghostty's `Termio.clearScreen` leaves it.
    pub(in crate::sessions) fn clearing(&self) -> Option<Clearing> {
        if matches!(self.terminal.active_screen(), Ok(ActiveScreen::Alternate)) {
            return None;
        }
        let is_at_prompt = self.terminal.is_cursor_at_prompt().unwrap_or(false);
        let cursor_row = self.terminal.cursor_y().unwrap_or(0);
        Some(clearing(is_at_prompt, cursor_row))
    }
}

/// The protocol's own deletion of every image placed on the screen, which answers nothing.
const DELETE_IMAGES: &[u8] = b"\x1b_Ga=d,d=A\x1b\\";

/// At a prompt the whole screen and history go and the shell redraws its
/// prompt; elsewhere the rows above the cursor, the history and every image go.
fn clearing(is_at_prompt: bool, cursor_row: u16) -> Clearing {
    if is_at_prompt {
        return Clearing {
            output: b"\x1b[2J\x1b[3J".to_vec(),
            asks_for_prompt: true,
        };
    }
    let mut output = Vec::new();
    if cursor_row > 0 {
        output.extend_from_slice(format!("\x1b[{cursor_row}S\x1b[{cursor_row}A").as_bytes());
    }
    output.extend_from_slice(b"\x1b[3J");
    output.extend_from_slice(DELETE_IMAGES);
    Clearing {
        output,
        asks_for_prompt: false,
    }
}

#[cfg(test)]
mod tests {
    use libghostty_vt::fmt::{Format, Formatter};
    use libghostty_vt::kitty::graphics::PlacementIterator;

    use super::*;
    use multishell_core::shared::terminal::{TerminalRules, TerminalSize};

    fn screen() -> Screen {
        Screen::new(TerminalSize {
            columns: 20,
            rows: 4,
            cell_width: 8,
            cell_height: 16,
        })
        .unwrap()
    }

    fn plain_text(screen: &Screen) -> String {
        let mut formatter = Formatter::new(&screen.terminal).unwrap();
        formatter.set_format(Format::Plain).unwrap();
        String::from_utf8(formatter.format_alloc(None).unwrap().to_vec()).unwrap()
    }

    #[test]
    fn away_from_a_prompt_the_rows_above_the_cursor_and_the_history_go() {
        let mut screen = screen();
        for line in 1..=6 {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
        screen.write(b"running");
        let clearing = screen.clearing().unwrap();
        assert!(!clearing.asks_for_prompt);
        screen.write(&clearing.output);
        assert_eq!(plain_text(&screen).trim_end(), "running");
        assert_eq!(screen.terminal.cursor_y().unwrap(), 0);
        assert_eq!(screen.terminal.cursor_x().unwrap(), 7);
    }

    #[test]
    fn at_a_prompt_everything_goes_and_the_shell_is_asked_to_draw_it_again() {
        let mut screen = screen();
        for line in 1..=6 {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
        screen.write(b"\x1b]133;A\x07$ ");
        let clearing = screen.clearing().unwrap();
        assert!(clearing.asks_for_prompt);
        screen.write(&clearing.output);
        assert_eq!(plain_text(&screen).trim(), "");
    }

    fn placed_images(screen: &Screen) -> usize {
        let graphics = screen.terminal.kitty_graphics().unwrap();
        let mut iterator = PlacementIterator::new().unwrap();
        let mut placements = iterator.update(&graphics).unwrap();
        std::iter::from_fn(|| placements.next().map(|_| ())).count()
    }

    #[test]
    fn away_from_a_prompt_the_images_go_wherever_the_cursor_is_and_no_program_is_told() {
        const RED_PIXEL: &str = "\x1b_Ga=T,f=24,s=1,v=1,q=2;/wAA\x1b\\";
        let mut screen = screen();
        screen.set_rules(&TerminalRules::default()).unwrap();
        for row in 1..=4 {
            screen.write(format!("\x1b[{row}H{RED_PIXEL}").as_bytes());
        }
        screen.write(b"\x1b[3Hrunning");
        assert_eq!(placed_images(&screen), 4);

        let clearing = screen.clearing().unwrap();
        let replies = screen.write(&clearing.output);

        assert_eq!(placed_images(&screen), 0);
        assert!(replies.is_empty(), "{replies:?}");
        assert_eq!(plain_text(&screen).trim_end(), "running");
    }

    #[test]
    fn the_other_screen_is_left_alone() {
        let mut screen = screen();
        screen.write(b"\x1b[?1049hvim");
        assert_eq!(screen.clearing(), None);
    }

    #[test]
    fn a_reset_empties_the_screen_and_its_history() {
        let mut screen = screen();
        for line in 1..=6 {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
        screen.write(RESET);
        assert_eq!(plain_text(&screen).trim(), "");
    }
}
