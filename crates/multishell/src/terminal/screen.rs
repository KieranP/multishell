//! The pane's own libghostty terminal, fed the daemon's snapshot and stream,
//! and what reads it: frame, key encoder and selection. Main thread only.

mod clipboard;
mod find;
mod frame_builder;
mod images;
mod links;
mod mouse_reports;
mod prompt_click;
mod selection;
mod text;

use std::rc::Rc;
use std::time::{Duration, Instant};

use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
use libghostty_vt::key::{self, OptionAsAlt};
use libghostty_vt::mode::Mode;
use libghostty_vt::mouse;
use libghostty_vt::paste;
use libghostty_vt::render::{CellIterator, RenderState, RowIterator};
use libghostty_vt::screen::Screen as ActiveScreen;
use libghostty_vt::selection::gesture::Gesture;
use libghostty_vt::terminal::ScrollViewport;
use multishell_daemon::terminal_snapshot::{self, SnapshotError};
use multishell_daemon::{TerminalSize, held_memory};

pub(crate) use clipboard::{ClipboardOffer, PasteOrigin, SelectionOffer};
pub(crate) use find::show_highlights;
pub(super) use images::shrunk_to_draw;
pub(crate) use mouse_reports::PointerReport;
pub(crate) use selection::GridPoint;

use super::config::TerminalSettings;
use super::frame::Frame;
use super::grid_geometry::SurfaceSize;
use super::input::KeyInput;
use super::prompt_marks::PromptMarks;
use super::terminal_colors::TerminalColors;

pub(crate) struct Screen {
    terminal: Terminal<'static>,
    render: RenderState<'static>,
    row_iterator: RowIterator<'static>,
    cell_iterator: CellIterator<'static>,
    image_reader: images::ImageReader,
    keys: key::Encoder<'static>,
    mouse: mouse::Encoder<'static>,
    gesture: Gesture<'static>,
    colors: TerminalColors,
    settings: TerminalSettings,
    size: TerminalSize,
    /// The search under the pane's find bar, while it has a find text.
    find: Option<find::Find>,
    /// The pane around the grid, as the pane last laid it out.
    surface: SurfaceSize,
    frame: Frame,
    is_frame_stale: bool,
    is_at_password_prompt: bool,
    prompt_marks: PromptMarks,
    clipboard: Rc<clipboard::ClipboardExchange>,
    /// What a click's time is measured from, for double and triple clicks.
    clock_origin: Instant,
    /// When the last click began, after `clock_origin`.
    last_press: Option<Duration>,
}

impl Screen {
    /// Replies to the program's queries are the daemon's to send, all but
    /// the clipboard's, which only the app has.
    pub(crate) fn new(
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal.set_default_mode(Mode::GRAPHEME_CLUSTER, settings.joins_graphemes)?;
        Self::around(terminal, size, settings, colors)
    }

    /// As the daemon's terminal was, with this app's limits and colours in
    /// place of the host's. Its size may have changed since.
    pub(crate) fn restored(
        snapshot: &[u8],
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, SnapshotError> {
        let terminal = terminal_snapshot::restored(snapshot)?;
        Ok(Self::around(terminal, size, settings, colors)?)
    }

    fn around(
        mut terminal: Terminal<'static>,
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, Error> {
        terminal
            .set_default_cursor_style(Some(settings.cursor_shape.vt_style()))?
            .set_default_cursor_blink(settings.cursor_blinks)?
            .set_scrollback_max_bytes(Some(settings.scrollback_bytes))?
            .set_scrollback_max_lines(settings.scrollback_lines)?
            .set_kitty_image_storage_limit(Some(settings.image_storage_limit.into()))?;
        terminal.resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        let clipboard = clipboard::register(&mut terminal)?;
        let mut mouse = mouse::Encoder::new()?;
        mouse.set_track_last_cell(true);
        let mut screen = Self {
            terminal,
            render: RenderState::new()?,
            row_iterator: RowIterator::new()?,
            cell_iterator: CellIterator::new()?,
            image_reader: images::ImageReader::new()?,
            keys: key::Encoder::new()?,
            mouse,
            gesture: Gesture::new()?,
            colors: colors.clone(),
            settings: settings.clone(),
            size,
            find: None,
            surface: SurfaceSize {
                width: u32::from(size.columns) * size.cell_width,
                height: u32::from(size.rows) * size.cell_height,
                padding_left: 0,
                padding_top: 0,
            },
            frame: Frame::default(),
            is_frame_stale: true,
            is_at_password_prompt: false,
            prompt_marks: PromptMarks::default(),
            last_press: None,
            clipboard,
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

    /// The user's file was read again: its defaults and limits take over,
    /// and the colours it and the theme give.
    pub(crate) fn set_settings(
        &mut self,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<(), Error> {
        self.terminal
            .set_default_cursor_style(Some(settings.cursor_shape.vt_style()))?
            .set_default_cursor_blink(settings.cursor_blinks)?
            .set_scrollback_max_bytes(Some(settings.scrollback_bytes))?
            .set_scrollback_max_lines(settings.scrollback_lines)?
            .set_kitty_image_storage_limit(Some(settings.image_storage_limit.into()))?;
        if settings.joins_graphemes != self.settings.joins_graphemes {
            self.terminal
                .set_default_mode(Mode::GRAPHEME_CLUSTER, settings.joins_graphemes)?;
        }
        self.settings = settings.clone();
        self.set_colors(colors)
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
        self.prompt_marks.read(bytes);
        self.withdraw_offer();
    }

    /// Ghostty draws its cursor as a lock there.
    pub(crate) fn set_at_password_prompt(&mut self, is_at_password_prompt: bool) {
        self.is_at_password_prompt = is_at_password_prompt;
    }

    pub(crate) fn size(&self) -> TerminalSize {
        self.size
    }

    /// Both screens, their scrollback and images.
    pub(crate) fn memory(&self) -> Option<u64> {
        held_memory(&self.terminal)
    }

    pub(crate) fn set_surface(&mut self, surface: SurfaceSize) {
        self.surface = surface;
    }

    pub(crate) fn opened_for(&self) -> Duration {
        self.clock_origin.elapsed()
    }

    pub(crate) fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.terminal
            .resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        self.size = size;
        self.is_frame_stale = true;
        Ok(())
    }

    pub(crate) fn encode_key(
        &mut self,
        input: &KeyInput,
        action: key::Action,
        option_as_alt: OptionAsAlt,
    ) -> Result<Vec<u8>, Error> {
        if self.settings.programs_may_lock_keyboard && self.mode(Mode::KAM) {
            return Ok(Vec::new());
        }
        // Syncing resets the encoder's Option setting, so it is set after.
        self.keys
            .set_options_from_terminal(&self.terminal)
            .set_macos_option_as_alt(option_as_alt);
        let mut event = key::Event::new()?;
        let mods = input.mods();
        let mut consumed = key::Mods::empty();
        if input.text.is_some() {
            consumed.set(key::Mods::SHIFT, mods.contains(key::Mods::SHIFT));
            consumed.set(
                key::Mods::ALT,
                mods.contains(key::Mods::ALT) && !input.is_alt_meta(option_as_alt),
            );
        }
        event
            .set_action(action)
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

    /// Ghostty's own rule: a program that asked for brackets runs nothing it
    /// is handed inside them.
    pub(crate) fn is_safe_to_paste(&self, text: &str) -> bool {
        !self.settings.clipboard_paste_protection
            || (self.settings.clipboard_paste_bracketed_safe && self.mode(Mode::BRACKETED_PASTE))
            || paste::is_safe(text)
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

    pub(crate) fn is_alternate_screen(&self) -> bool {
        matches!(self.terminal.active_screen(), Ok(ActiveScreen::Alternate))
    }

    /// Alternate scroll (mode 1007): the wheel as arrow keys on the other
    /// screen, as `less` and `vim` expect.
    pub(crate) fn has_alternate_scroll(&self) -> bool {
        self.mode(Mode::ALT_SCROLL)
    }

    pub(crate) fn has_application_cursor_keys(&self) -> bool {
        self.mode(Mode::DECCKM)
    }

    /// Whether the program asked to hear of the keyboard coming and going
    /// (mode 1004).
    pub(crate) fn reports_focus(&self) -> bool {
        self.mode(Mode::FOCUS_EVENT)
    }

    /// The cursor's column and row on the program's screen.
    pub(crate) fn cursor_wherever_scrolled(&self) -> Option<(u16, u16)> {
        let column = self.terminal.cursor_x().ok()?;
        let row = self.terminal.cursor_y().ok()?;
        Some((column, row))
    }

    pub(crate) fn scroll(&mut self, scroll: ScrollViewport) {
        if self.terminal.scroll_viewport(scroll).is_ok() {
            self.is_frame_stale = true;
        }
    }

    /// Whether the cursor drawn now is one that blinks, as the program or
    /// `cursor-style-blink` set it.
    pub(crate) fn cursor_blinks(&mut self) -> bool {
        self.frame().cursor.is_some_and(|cursor| cursor.blinks)
    }

    pub(crate) fn frame(&mut self) -> &Frame {
        self.update_frame();
        &self.frame
    }
}

/// `\x1b[200~` and `\x1b[201~` around a bracketed paste.
const PASTE_BRACKETS_LENGTH: usize = 12;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::terminal::input::{committed_key, key_input};
    use crate::theme::default_theme;

    pub(in crate::terminal) fn screen_of(
        columns: u16,
        rows: u16,
        settings: &TerminalSettings,
    ) -> Screen {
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

    /// As a pane that attaches to a session showing what `screen` does.
    fn reattached(screen: &mut Screen, size: TerminalSize) -> Screen {
        let snapshot = terminal_snapshot::taken_of(&mut screen.terminal).unwrap();
        Screen::restored(&snapshot, size, &screen.settings, &screen.colors).unwrap()
    }

    #[test]
    fn a_reattach_under_a_full_screen_program_keeps_the_main_screen_and_its_scrollback() {
        let mut session = screen();
        session.write(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\x1b[?1049h\x1b[Hfull screen");
        let size = session.size;
        let mut again = reattached(&mut session, size);
        assert_eq!(again.text(true).unwrap().trim_end(), "full screen");
        again.write(b"\x1b[?1049l");
        assert_eq!(again.text(true).unwrap().trim_end(), "1\n2\n3\n4\n5\n6");
    }

    #[test]
    fn an_unlimited_scrollback_keeps_the_first_of_many_pages() {
        let settings = TerminalSettings {
            scrollback_bytes: usize::MAX,
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(80, 24, &settings);
        screen.write(b"the top\r\n");
        for line in 1..=5000 {
            screen.write(format!("{line}\r\n").as_bytes());
        }
        assert!(screen.text(true).unwrap().starts_with("the top\n"));
    }

    #[test]
    fn a_reattached_screen_has_the_apps_colours_and_the_programs_own() {
        let program_background = [1, 2, 3];
        let mut session = screen();
        session.write(b"\x1b]4;1;rgb:01/02/03\x07\x1b[41m \x1b[42m \x1b[0mtext");
        let mut daemon_terminal = session.terminal;
        daemon_terminal
            .set_default_fg_color(None)
            .unwrap()
            .set_default_bg_color(None)
            .unwrap()
            .set_default_color_palette(None)
            .unwrap();
        let snapshot = terminal_snapshot::taken_of(&mut daemon_terminal).unwrap();
        let again =
            Screen::restored(&snapshot, session.size, &session.settings, &session.colors).unwrap();

        let palette = again.terminal.color_palette().unwrap().0;
        let of = |it: libghostty_vt::color::Rgb| [it.r, it.g, it.b];
        assert_eq!(of(palette[1]), program_background);
        assert_eq!(of(palette[2]), of(session.colors.palette[2]));
        assert_eq!(
            again.terminal.fg_color().unwrap().map(of),
            Some(of(session.colors.foreground))
        );
    }

    #[test]
    fn a_screen_reattached_after_its_pane_changed_size_fits_the_pane() {
        let mut session = screen();
        session.write(b"a line of twenty one");
        let narrower = TerminalSize {
            columns: 10,
            ..session.size
        };
        let again = reattached(&mut session, narrower);
        assert_eq!(again.size(), narrower);
        assert_eq!(again.terminal.cols().unwrap(), 10);
        assert_eq!(again.text(true).unwrap().trim_end(), "a line of twenty one");
    }

    fn press(screen: &mut Screen, input: &KeyInput) -> Vec<u8> {
        screen
            .encode_key(input, key::Action::Press, OptionAsAlt::False)
            .unwrap()
    }

    fn typed(screen: &mut Screen, keystroke: &'static str) -> Vec<u8> {
        let keystroke = gpui::Keystroke::parse(keystroke).unwrap();
        let input = key_input(&keystroke).unwrap();
        press(screen, &input)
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
    fn composed_text_reaches_the_program_as_typed_even_under_kittys_protocol() {
        let mut screen = screen();
        let accent = committed_key(None, "é");
        assert_eq!(press(&mut screen, &accent), "é".as_bytes());
        screen.write(b"\x1b[>31u");
        assert_eq!(press(&mut screen, &accent), "é".as_bytes());
    }

    #[test]
    fn a_paste_is_bracketed_only_when_the_program_asked() {
        let mut screen = screen();
        assert_eq!(screen.encode_paste("a\nb"), b"a\rb");
        screen.write(b"\x1b[?2004h");
        assert_eq!(screen.encode_paste("a\nb"), b"\x1b[200~a\nb\x1b[201~");
    }

    #[test]
    fn a_paste_of_lines_is_unsafe_unless_the_program_brackets_it_or_the_settings_say_otherwise() {
        let judged = |settings: &TerminalSettings, is_bracketed: bool| {
            let mut screen = screen_of(20, 4, settings);
            if is_bracketed {
                screen.write(b"\x1b[?2004h");
            }
            screen.is_safe_to_paste("a\nb")
        };
        let default = TerminalSettings::default();
        assert!(screen().is_safe_to_paste("ls -la"));
        assert!(!judged(&default, false));
        assert!(judged(&default, true));

        let asks_even_bracketed = TerminalSettings {
            clipboard_paste_bracketed_safe: false,
            ..TerminalSettings::default()
        };
        assert!(!judged(&asks_even_bracketed, true));

        let never_asks = TerminalSettings {
            clipboard_paste_protection: false,
            ..TerminalSettings::default()
        };
        assert!(judged(&never_asks, false));
    }

    #[test]
    fn a_pasted_escape_cannot_end_the_paste_or_start_a_sequence_of_its_own() {
        let mut screen = screen();
        screen.write(b"\x1b[?2004h");
        assert_eq!(
            screen.encode_paste("a\x1b[201~\x03b"),
            b"\x1b[200~a [201~ b\x1b[201~"
        );
    }

    #[test]
    fn the_other_screen_and_the_wheel_modes_are_read_from_what_the_program_set() {
        let mut screen = screen();
        assert!(!screen.is_alternate_screen());
        assert!(!screen.has_application_cursor_keys());
        screen.write(b"\x1b[?1049h\x1b[?1h");
        assert!(screen.is_alternate_screen());
        assert!(screen.has_application_cursor_keys());
        assert!(screen.has_alternate_scroll());
        screen.write(b"\x1b[?1007l");
        assert!(!screen.has_alternate_scroll());
    }
}
