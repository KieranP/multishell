//! The pane's own libghostty terminal, fed the daemon's snapshot and stream,
//! and what reads it: frame, key encoder and selection. Main thread only.

mod frame_builder;
mod selection;

use std::time::Instant;

use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
use libghostty_vt::key::{self, OptionAsAlt};
use libghostty_vt::mode::Mode;
use libghostty_vt::paste;
use libghostty_vt::render::{CellIterator, RenderState, RowIterator};
use libghostty_vt::selection::gesture::Gesture;
use libghostty_vt::terminal::ScrollViewport;
use multishell_daemon::TerminalSize;

pub(crate) use selection::GridPoint;

use super::config::TerminalSettings;
use super::frame::Frame;
use super::input::KeyInput;
use super::terminal_colors::TerminalColors;

pub(crate) struct Screen {
    terminal: Terminal<'static>,
    render: RenderState<'static>,
    row_iterator: RowIterator<'static>,
    cell_iterator: CellIterator<'static>,
    keys: key::Encoder<'static>,
    gesture: Gesture<'static>,
    colors: TerminalColors,
    settings: TerminalSettings,
    size: TerminalSize,
    frame: Frame,
    is_frame_stale: bool,
    /// What a click's time is measured from, for double and triple clicks.
    clock_origin: Instant,
}

impl Screen {
    /// Replies to the program's queries are the daemon's to send, so this
    /// terminal registers no effects and its own are dropped.
    pub(crate) fn new(
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal
            .set_default_cursor_style(Some(settings.cursor_shape.vt_style()))?
            .set_default_cursor_blink(settings.cursor_blinks)?
            .set_scrollback_max_bytes(settings.scrollback_bytes)?
            .set_scrollback_max_lines(settings.scrollback_lines)?;
        terminal.resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        let mut screen = Self {
            terminal,
            render: RenderState::new()?,
            row_iterator: RowIterator::new()?,
            cell_iterator: CellIterator::new()?,
            keys: key::Encoder::new()?,
            gesture: Gesture::new()?,
            colors: colors.clone(),
            settings: settings.clone(),
            size,
            frame: Frame::default(),
            is_frame_stale: true,
            clock_origin: Instant::now(),
        };
        screen.set_colors(colors)?;
        Ok(screen)
    }

    /// A theme changed: the defaults move, and so does every cell drawn in them.
    pub(crate) fn set_colors(&mut self, colors: &TerminalColors) -> Result<(), Error> {
        self.terminal
            .set_default_fg_color(Some(colors.foreground))?
            .set_default_bg_color(Some(colors.background))?
            .set_default_cursor_color(Some(colors.cursor))?
            .set_default_color_palette(Some(libghostty_vt::color::Palette(colors.palette)))?;
        self.colors = colors.clone();
        self.is_frame_stale = true;
        Ok(())
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
    }

    pub(crate) fn size(&self) -> TerminalSize {
        self.size
    }

    pub(crate) fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.terminal
            .resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        self.size = size;
        self.is_frame_stale = true;
        Ok(())
    }

    pub(crate) fn encode_key(&mut self, input: &KeyInput) -> Result<Vec<u8>, Error> {
        // Syncing resets the encoder's Option setting, so it is set after.
        self.keys
            .set_options_from_terminal(&self.terminal)
            .set_macos_option_as_alt(self.settings.option_as_alt);
        let mut event = key::Event::new()?;
        let mods = input.mods();
        let mut consumed = key::Mods::empty();
        if input.text.is_some() {
            consumed.set(key::Mods::SHIFT, mods.contains(key::Mods::SHIFT));
            consumed.set(
                key::Mods::ALT,
                mods.contains(key::Mods::ALT) && !option_is_alt(self.settings.option_as_alt),
            );
        }
        event
            .set_action(key::Action::Press)
            .set_key(input.key)
            .set_mods(mods)
            .set_consumed_mods(consumed)
            .set_utf8(input.text.clone());
        if let Some(unshifted) = input.unshifted {
            event.set_unshifted_codepoint(unshifted);
        }
        let mut bytes = Vec::new();
        self.keys.encode_to_vec(&event, &mut bytes)?;
        Ok(bytes)
    }

    /// Bracketed if the program asked, else with newlines as carriage
    /// returns; control bytes that could run a command become spaces.
    pub(crate) fn encode_paste(&self, text: &str) -> Vec<u8> {
        let is_bracketed = self.mode(Mode::BRACKETED_PASTE);
        let mut data = text.as_bytes().to_vec();
        let mut encoded = vec![0; data.len() + PASTE_BRACKETS_LENGTH];
        match paste::encode(&mut data, is_bracketed, &mut encoded) {
            Ok(length) => {
                encoded.truncate(length);
                encoded
            }
            Err(_) => Vec::new(),
        }
    }

    fn mode(&self, mode: Mode) -> bool {
        self.terminal.mode(mode).unwrap_or(false)
    }

    /// A program on the other screen with alternate scroll on reads the
    /// wheel as arrow keys, as `less` and `vim` expect.
    pub(crate) fn takes_wheel_as_arrows(&self) -> bool {
        let is_alternate_screen = self.mode(Mode::ALT_SCREEN_SAVE)
            || self.mode(Mode::ALT_SCREEN)
            || self.mode(Mode::ALT_SCREEN_LEGACY);
        is_alternate_screen && self.mode(Mode::ALT_SCROLL)
    }

    pub(crate) fn scroll(&mut self, scroll: ScrollViewport) {
        if self.terminal.scroll_viewport(scroll).is_ok() {
            self.is_frame_stale = true;
        }
    }

    pub(crate) fn frame(&mut self) -> &Frame {
        self.update_frame();
        &self.frame
    }
}

/// `\x1b[200~` and `\x1b[201~` around a bracketed paste.
const PASTE_BRACKETS_LENGTH: usize = 12;

/// Whether the Option key acts as Alt, per `macos-option-as-alt`; either side
/// counts, as GPUI does not say which is held. Off a Mac, Alt is always Alt.
fn option_is_alt(option_as_alt: OptionAsAlt) -> bool {
    !cfg!(target_os = "macos") || option_as_alt != OptionAsAlt::False
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::input::key_input;
    use crate::theme::default_theme;

    pub(super) fn screen_of(columns: u16, rows: u16, settings: &TerminalSettings) -> Screen {
        let colors = TerminalColors::new(default_theme(), settings);
        let size = TerminalSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        };
        Screen::new(size, settings, &colors).unwrap()
    }

    fn screen() -> Screen {
        screen_of(20, 4, &TerminalSettings::default())
    }

    fn typed(screen: &mut Screen, keystroke: &'static str) -> Vec<u8> {
        let keystroke = gpui::Keystroke::parse(keystroke).unwrap();
        let input = key_input(&keystroke).unwrap();
        screen.encode_key(&input).unwrap()
    }

    #[test]
    fn a_letter_types_itself_and_control_with_it_sends_the_control_byte() {
        let mut screen = screen();
        assert_eq!(typed(&mut screen, "a->a"), b"a");
        assert_eq!(typed(&mut screen, "shift-a->A"), b"A");
        assert_eq!(typed(&mut screen, "ctrl-c"), b"\x03");
        assert_eq!(typed(&mut screen, "enter"), b"\r");
        assert_eq!(typed(&mut screen, "backspace"), b"\x7f");
    }

    #[test]
    fn an_arrow_follows_the_programs_cursor_key_mode() {
        let mut screen = screen();
        assert_eq!(typed(&mut screen, "up"), b"\x1b[A");
        screen.write(b"\x1b[?1h");
        assert_eq!(typed(&mut screen, "up"), b"\x1bOA");
    }

    #[test]
    fn a_paste_is_bracketed_only_when_the_program_asked() {
        let mut screen = screen();
        assert_eq!(screen.encode_paste("a\nb"), b"a\rb");
        screen.write(b"\x1b[?2004h");
        assert_eq!(screen.encode_paste("a\nb"), b"\x1b[200~a\nb\x1b[201~");
    }

    #[test]
    fn the_wheel_becomes_arrows_only_on_the_other_screen_with_alternate_scroll() {
        let mut screen = screen();
        assert!(!screen.takes_wheel_as_arrows());
        screen.write(b"\x1b[?1049h\x1b[?1007h");
        assert!(screen.takes_wheel_as_arrows());
    }
}
