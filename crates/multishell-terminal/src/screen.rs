//! The pane's own libghostty terminal, fed the daemon's snapshot and stream,
//! and what reads it: frame, key encoder and selection. Main thread only.

mod blink_mode;
mod cell_colors;
mod clipboard;
mod cut_sequence;
mod effect_handler;
mod find;
mod focus_request;
mod frame_builder;
mod frame_hold;
mod images;
mod links;
mod mouse_reports;
mod own_width;
mod places;
mod prompt_click;
mod prompt_marks;
mod prompt_redraw;
mod selection;
mod shift_request;
mod text;
mod whole_erase;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use libghostty_vt::color::Rgb;
use libghostty_vt::error::Error;
use libghostty_vt::key::{self, OptionAsAlt};
use libghostty_vt::mode::Mode;
use libghostty_vt::screen::Screen as ActiveScreen;
use libghostty_vt::selection::gesture::Gesture;
use libghostty_vt::terminal::ScrollViewport;
use libghostty_vt::{Terminal, mouse, paste};
use multishell_core::shared::mode_changes::ModeChangeReader;
use multishell_core::shared::terminal::{ERASE_PROMPTS_ON_RESIZE, TerminalSize, WIDTH_SWITCH_MODE};

pub use clipboard::{ClipboardKind, ClipboardOffer, SelectionOffer};
pub use find::show_highlights;
pub(crate) use images::shrunk_to_draw;
pub use mouse_reports::PointerReport;

use self::blink_mode::CURSOR_BLINK;
use self::effect_handler::EffectHandler;
use self::focus_request::FocusRequest;
use self::frame_builder::FrameBuilder;
use self::frame_hold::ShownFrame;
use self::prompt_marks::PromptMarks;
use self::shift_request::ShiftRequest;
use self::whole_erase::WholeEraseReader;
use super::config::TerminalSettings;
use super::frame::Frame;
use super::grid_geometry::{GridCell, SurfaceSize};
use super::input::KeyInput;
use super::terminal_colors::TerminalColors;

pub struct Screen {
    terminal: Terminal<'static>,
    keys: key::Encoder<'static>,
    mouse: mouse::Encoder<'static>,
    gesture: Gesture<'static>,
    settings: TerminalSettings,
    size: TerminalSize,
    /// The search under the pane's find bar, while it has a find text.
    find: Option<find::Find>,
    /// The pane around the grid, as the pane last laid it out.
    surface: SurfaceSize,
    /// Shared with what the terminal calls as a program starts to hold its output.
    shown: Rc<RefCell<ShownFrame>>,
    prompt_marks: PromptMarks,
    blink_mode: ModeChangeReader,
    width_mode: ModeChangeReader,
    focus_request: FocusRequest,
    shift_request: ShiftRequest,
    whole_erase: WholeEraseReader,
    clipboard: Rc<clipboard::ClipboardExchange>,
    /// What a click's time is measured from, for double and triple clicks.
    clock_origin: Instant,
    /// When the last click began, after `clock_origin`.
    last_press: Option<Duration>,
}

impl Screen {
    /// Replies to the program's queries are the daemon's to send, all but
    /// the clipboard's, which only the app has.
    pub fn new(
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal.vt_write(ERASE_PROMPTS_ON_RESIZE);
        terminal.set_default_mode(Mode::GRAPHEME_CLUSTER, settings.joins_graphemes)?;
        Self::around(terminal, size, settings, colors)
    }

    /// As the daemon's `terminal` was, with this app's limits and colours in
    /// place of the host's. Its size may have changed since.
    pub fn around(
        mut terminal: Terminal<'static>,
        size: TerminalSize,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<Self, Error> {
        apply_defaults_and_limits(&mut terminal, settings)?;
        terminal.resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        let clipboard = Rc::<clipboard::ClipboardExchange>::default();
        let builder = FrameBuilder::new(settings, colors)?;
        let shown = Rc::new(RefCell::new(ShownFrame::new(builder)));
        let effects = EffectHandler {
            clipboard: Rc::clone(&clipboard),
            shown: Rc::clone(&shown),
        };
        effects.register(&mut terminal)?;
        let mut mouse = mouse::Encoder::new()?;
        mouse.set_track_last_cell(true);
        let mut screen = Self {
            terminal,
            keys: key::Encoder::new()?,
            mouse,
            gesture: Gesture::new()?,
            settings: settings.clone(),
            size,
            find: None,
            surface: SurfaceSize {
                width: u32::from(size.columns) * size.cell_width,
                height: u32::from(size.rows) * size.cell_height,
                padding_left: 0,
                padding_top: 0,
            },
            shown,
            prompt_marks: PromptMarks::default(),
            blink_mode: ModeChangeReader::of(CURSOR_BLINK),
            width_mode: ModeChangeReader::of(WIDTH_SWITCH_MODE),
            focus_request: FocusRequest::default(),
            shift_request: ShiftRequest::default(),
            whole_erase: WholeEraseReader::default(),
            last_press: None,
            clipboard,
            clock_origin: Instant::now(),
        };
        screen.set_colors(colors)?;
        Ok(screen)
    }

    /// A theme changed: the defaults move, and so does every cell drawn in them.
    pub fn set_colors(&mut self, colors: &TerminalColors) -> Result<(), Error> {
        self.terminal
            .set_default_fg_color(Some(colors.foreground))?
            .set_default_bg_color(Some(colors.background))?
            .set_default_cursor_color(Some(colors.cursor))?
            .set_default_color_palette(Some(libghostty_vt::color::Palette(colors.palette)))?;
        self.shown.borrow_mut().builder.set_colors(colors);
        Ok(())
    }

    /// The user's file was read again: its defaults and limits take over,
    /// and the colours it and the theme give.
    pub fn set_settings(
        &mut self,
        settings: &TerminalSettings,
        colors: &TerminalColors,
    ) -> Result<(), Error> {
        apply_defaults_and_limits(&mut self.terminal, settings)?;
        if settings.joins_graphemes != self.settings.joins_graphemes {
            self.terminal
                .set_default_mode(Mode::GRAPHEME_CLUSTER, settings.joins_graphemes)?;
        }
        self.settings = settings.clone();
        self.shown.borrow_mut().builder.set_settings(settings);
        self.set_colors(colors)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        self.shift_request.read(bytes);
        self.focus_request.read(bytes);
        self.parse_scrolling_to_erases(bytes);
        self.prompt_marks.read(bytes);
        self.withdraw_offer();
    }

    /// Whether that changes how the cursor is drawn.
    pub fn set_at_password_prompt(&mut self, is_at_password_prompt: bool) -> bool {
        let builder = &mut self.shown.borrow_mut().builder;
        builder.set_at_password_prompt(is_at_password_prompt)
    }

    #[inline]
    pub fn size(&self) -> TerminalSize {
        self.size
    }

    #[inline]
    pub fn terminal(&self) -> &Terminal<'static> {
        &self.terminal
    }

    pub fn set_surface(&mut self, surface: SurfaceSize) {
        self.surface = surface;
    }

    #[inline]
    pub fn opened_for(&self) -> Duration {
        self.clock_origin.elapsed()
    }

    pub fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.keeping_prompt_in_view(|screen| {
            screen.resize_terminal_in_hold(size)?;
            screen.size = size;
            screen.mark_frame_stale();
            Ok(())
        })
    }

    pub fn encode_key(
        &mut self,
        input: &KeyInput,
        action: key::Action,
        option_as_alt: OptionAsAlt,
    ) -> Result<Vec<u8>, Error> {
        if self.settings.programs_may_lock_keyboard && self.is_mode_on(Mode::KAM) {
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
            let is_alt_in_text = !input.is_alt_remapped && !input.is_alt_meta(option_as_alt);
            consumed.set(
                key::Mods::ALT,
                mods.contains(key::Mods::ALT) && is_alt_in_text,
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

    /// Ghostty's own rule: a program that asked for brackets runs nothing it is handed inside
    /// them, and text that would end them is never trusted.
    pub fn is_safe_to_paste(&self, text: &str) -> bool {
        let is_held_in_brackets = || {
            self.settings.trusts_bracketed_paste
                && self.is_mode_on(Mode::BRACKETED_PASTE)
                && !text.contains(PASTE_END)
        };
        !self.settings.asks_before_unsafe_paste || is_held_in_brackets() || paste::is_safe(text)
    }

    /// Bracketed if the program asked, else with newlines as carriage
    /// returns; control bytes that could run a command become spaces.
    pub fn encode_paste(&self, text: &str) -> Vec<u8> {
        let is_bracketed = self.is_mode_on(Mode::BRACKETED_PASTE);
        let mut data = text.as_bytes().to_vec();
        let mut encoded = vec![0; PASTE_START.len() + data.len() + PASTE_END.len()];
        match paste::encode(&mut data, is_bracketed, &mut encoded) {
            Ok(length) => {
                encoded.truncate(length);
                encoded
            }
            Err(_) => Vec::new(),
        }
    }

    /// The shown frame's, which is the program's own where it set or reversed it.
    pub fn background(&mut self) -> Rgb {
        self.update_frame();
        self.shown.borrow().builder.frame().background
    }

    /// As the program set it, or its background while it has the screen reversed.
    pub fn default_foreground(&self) -> Option<Rgb> {
        let in_force = match self.is_mode_on(Mode::REVERSE_COLORS) {
            true => self.terminal.bg_color(),
            false => self.terminal.fg_color(),
        };
        in_force.ok().flatten()
    }

    fn is_mode_on(&self, mode: Mode) -> bool {
        self.terminal.mode(mode).unwrap_or(false)
    }

    pub fn is_alternate_screen(&self) -> bool {
        matches!(self.terminal.active_screen(), Ok(ActiveScreen::Alternate))
    }

    /// Whether the program asked for clicks made with Shift or gave them up, if it said.
    pub fn program_asks_for_shift(&self) -> Option<bool> {
        self.shift_request.asked()
    }

    /// For a screen made of a daemon's terminal, whose program asked before.
    pub fn restore_shift_request(&mut self, asked: Option<bool>) {
        self.shift_request = ShiftRequest::as_restored(asked);
    }

    /// Alternate scroll (mode 1007): the wheel as arrow keys on the other
    /// screen, as `less` and `vim` expect.
    pub fn has_alternate_scroll(&self) -> bool {
        self.is_mode_on(Mode::ALT_SCROLL)
    }

    pub fn has_application_cursor_keys(&self) -> bool {
        self.is_mode_on(Mode::DECCKM)
    }

    /// Whether the program asked to hear of the keyboard coming and going
    /// (mode 1004).
    pub fn reports_focus(&self) -> bool {
        self.is_mode_on(Mode::FOCUS_EVENT)
    }

    /// The cursor's cell on the program's screen, which may not be in view.
    pub fn cursor_wherever_scrolled(&self) -> Option<GridCell> {
        Some(GridCell {
            column: self.terminal.cursor_x().ok()?,
            row: self.terminal.cursor_y().ok()?,
        })
    }

    pub fn scroll(&mut self, scroll: ScrollViewport) {
        if self.terminal.scroll_viewport(scroll).is_ok() {
            self.mark_frame_stale();
        }
    }

    /// As it is drawn, which lets the next hold keep a newer one.
    pub fn frame(&mut self) -> Frame {
        self.update_frame();
        let mut shown = self.shown.borrow_mut();
        shown.note_drawn();
        shown.builder.frame().clone()
    }

    fn update_frame(&mut self) {
        self.shown.borrow_mut().update(&self.terminal);
    }

    /// Something all of the frame depends on changed.
    fn mark_frame_stale(&self) {
        self.shown.borrow_mut().builder.mark_stale();
    }

    #[cfg(test)]
    fn colors(&self) -> TerminalColors {
        self.shown.borrow().builder.colors().clone()
    }
}

fn apply_defaults_and_limits(
    terminal: &mut Terminal<'static>,
    settings: &TerminalSettings,
) -> Result<(), Error> {
    terminal
        .set_default_cursor_style(Some(settings.cursor_shape.vt_style()))?
        .enable_default_cursor_blink(settings.cursor_blinks)?
        .set_scrollback_max_bytes(Some(settings.scrollback_bytes))?
        .set_scrollback_max_lines(settings.scrollback_lines)?
        .set_kitty_image_storage_limit(Some(settings.image_storage_limit.into()))?
        .set_clipboard_write_max_bytes(Some(settings.clipboard_write_limit))?;
    Ok(())
}

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";
const ESCAPE: u8 = 0x1b;

#[cfg(test)]
pub(super) mod tests {
    use multishell_daemon::terminal_snapshot;
    use multishell_ui::theme::default_theme;

    use super::*;
    use crate::input::committed_key;
    use crate::test_support::pressed;

    pub(crate) fn screen_of(columns: u16, rows: u16, settings: &TerminalSettings) -> Screen {
        let colors = TerminalColors::new(default_theme(), settings);
        let size = TerminalSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        };
        Screen::new(size, settings, &colors).unwrap()
    }

    pub(super) fn screen() -> Screen {
        screen_of(20, 4, &TerminalSettings::default())
    }

    pub(super) fn top_row_text(screen: &mut Screen) -> String {
        screen.frame().rows[0].text.trim_end().to_owned()
    }

    /// As a pane that attaches to a session showing what `screen` does.
    pub(super) fn reattached(screen: &mut Screen, size: TerminalSize) -> Screen {
        let snapshot = terminal_snapshot::taken_of(&mut screen.terminal).unwrap();
        let terminal = terminal_snapshot::restored(&snapshot).unwrap();
        Screen::around(terminal, size, &screen.settings, &screen.colors()).unwrap()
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
        let colors = session.colors();
        let mut daemon_terminal = session.terminal;
        daemon_terminal
            .set_default_fg_color(None)
            .unwrap()
            .set_default_bg_color(None)
            .unwrap()
            .set_default_color_palette(None)
            .unwrap();
        let snapshot = terminal_snapshot::taken_of(&mut daemon_terminal).unwrap();
        let terminal = terminal_snapshot::restored(&snapshot).unwrap();
        let again = Screen::around(terminal, session.size, &session.settings, &colors).unwrap();

        let palette = again.terminal.color_palette().unwrap().0;
        let of = |it: Rgb| [it.r, it.g, it.b];
        assert_eq!(of(palette[1]), program_background);
        assert_eq!(of(palette[2]), of(colors.palette[2]));
        assert_eq!(
            again.terminal.fg_color().unwrap().map(of),
            Some(of(colors.foreground))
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
        press(screen, &pressed(keystroke))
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
    fn a_paste_that_ends_its_own_brackets_is_unsafe_however_far_brackets_are_trusted() {
        let judged = |settings: &TerminalSettings| {
            let mut screen = screen_of(20, 4, settings);
            screen.write(b"\x1b[?2004h");
            screen.is_safe_to_paste("ls\x1b[201~\nrm -rf x")
        };
        assert!(!judged(&TerminalSettings::default()));

        let never_asks = TerminalSettings {
            asks_before_unsafe_paste: false,
            ..TerminalSettings::default()
        };
        assert!(judged(&never_asks));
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
            trusts_bracketed_paste: false,
            ..TerminalSettings::default()
        };
        assert!(!judged(&asks_even_bracketed, true));

        let never_asks = TerminalSettings {
            asks_before_unsafe_paste: false,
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
