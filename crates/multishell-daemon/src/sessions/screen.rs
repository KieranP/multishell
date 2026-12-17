//! A session's terminal as the daemon keeps it: the truth an attaching app is given, what answers
//! the program's queries whatever the app is doing, and what the shell says of itself through it.

mod clearing;
mod color_reports;

use std::cell::Cell;
use std::mem;
use std::rc::Rc;

use libghostty_vt::Terminal;
use libghostty_vt::color::{Palette, Rgb};
use libghostty_vt::effect::{
    self, ClipboardReadError, ClipboardWriteError, ProgramStatusKind, ProgramStatusState,
    SemanticPrompt, SemanticPromptKind,
};
use libghostty_vt::error::Error;
use libghostty_vt::mode::Mode;
use libghostty_vt::report::{ColorScheme, SizeReportSize};
use libghostty_vt::terminal::{CompressionMode, CompressionResult};

use super::agent_states::{BlockedReason, ProgramState, ProgramStatus};
use crate::control::bounded_message;
use crate::protocol::{ClipboardRequest, ColorReports, SessionColors, TerminalRules, TerminalSize};
use crate::terminal_snapshot::{self, MOST_SCROLLBACK_BYTES};

pub(super) use clearing::{FORM_FEED, RESET};

/// Something the program's output told the terminal, in the order it came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ScreenEvent {
    Bell,
    /// Empty where the program cleared it.
    Title(String),
    /// The raw report, which `working_directory` reads.
    Directory(Vec<u8>),
    PromptStarted,
    CommandStarted,
    CommandFinished(Option<i32>),
    /// What the program said of itself over OSC 7501.
    ProgramStatus(ProgramStatus),
}

/// What libghostty asks of its host while it parses, gathered for the session.
struct Answers {
    /// Replies to the program's queries, bound for the pty.
    replies: Vec<u8>,
    size: SizeReportSize,
    /// `None` until the app says, and then no program is told any.
    color_scheme: Option<ColorScheme>,
    color_reports: ColorReports,
    enquiry_answer: String,
    events: Vec<ScreenEvent>,
    clipboard: Option<ClipboardQuestion>,
    /// Shared, as libghostty writes a refusal from inside the call that makes it.
    is_refusing: Rc<Cell<bool>>,
}

/// What the program asked of the clipboard, and the refusal it is sent where
/// no app is there to answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ClipboardQuestion {
    pub(super) request: ClipboardRequest,
    pub(super) refusal: Vec<u8>,
}

/// What a terminal's pages and images hold, its other screen included. It
/// looks at every page, so it is for a reading a second and no more.
pub fn held_memory(terminal: &Terminal<'_>) -> Option<u64> {
    let usage = terminal.memory_usage().ok()?;
    let screens = [usage.primary, usage.alternate];
    Some(
        screens
            .iter()
            .map(|screen| screen.resident_bytes + screen.image_bytes)
            .sum(),
    )
}

impl effect::OnPtyWrite for Answers {
    fn on_pty_write(&mut self, _terminal: &Terminal<'_>, data: &[u8]) {
        if self.is_refusing.get() {
            let question = self.clipboard.get_or_insert_default();
            question.refusal.extend_from_slice(data);
        } else {
            let told = color_reports::told(data, self.color_reports);
            self.replies.extend_from_slice(&told);
        }
    }
}

impl effect::OnClipboardRead for Answers {
    fn on_clipboard_read<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        read: effect::ClipboardRead<'t>,
    ) -> effect::Replied {
        let request = &mut self.clipboard.get_or_insert_default().request;
        if read.mimes().len() == 0 {
            request.lists_types = true;
        } else {
            request.reads_contents = true;
        }
        let is_refusing = Rc::clone(&self.is_refusing);
        is_refusing.set(true);
        let replied = read.reply(Err(ClipboardReadError::Denied)).finish();
        is_refusing.set(false);
        replied
    }
}

impl effect::OnClipboardWrite for Answers {
    fn on_clipboard_write<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        write: effect::ClipboardWrite<'t>,
    ) -> effect::Replied {
        self.clipboard.get_or_insert_default();
        let is_refusing = Rc::clone(&self.is_refusing);
        is_refusing.set(true);
        let replied = write.reply(Err(ClipboardWriteError::Denied)).finish();
        is_refusing.set(false);
        replied
    }
}

impl effect::OnEnquiry for Answers {
    /// Queued here, as what is returned may not be borrowed from the answers.
    fn on_enquiry<'t>(&mut self, _terminal: &'t Terminal<'_>) -> Option<&'t [u8]> {
        self.replies
            .extend_from_slice(self.enquiry_answer.as_bytes());
        None
    }
}

impl effect::OnColorScheme for Answers {
    fn on_color_scheme(&mut self, _terminal: &Terminal<'_>) -> Option<ColorScheme> {
        self.color_scheme
    }
}

impl effect::OnSize for Answers {
    fn on_size(&mut self, _terminal: &Terminal<'_>) -> Option<SizeReportSize> {
        Some(self.size)
    }
}

impl effect::OnBell for Answers {
    fn on_bell(&mut self, _terminal: &Terminal<'_>) {
        self.events.push(ScreenEvent::Bell);
    }
}

impl effect::OnTitleChanged for Answers {
    fn on_title_changed(&mut self, terminal: &Terminal<'_>) {
        let title = terminal.title().unwrap_or_default();
        self.events.push(ScreenEvent::Title(
            String::from_utf8_lossy(title).into_owned(),
        ));
    }
}

impl effect::OnPwdChanged for Answers {
    fn on_pwd_changed(&mut self, terminal: &Terminal<'_>) {
        let report = terminal.pwd().unwrap_or_default();
        self.events.push(ScreenEvent::Directory(report.to_vec()));
    }
}

impl effect::OnSemanticPrompt for Answers {
    fn on_semantic_prompt<'t>(&mut self, _terminal: &'t Terminal<'_>, report: SemanticPrompt<'t>) {
        // A step a later libghostty adds is not one the session acts on.
        let event = match report.kind() {
            Ok(SemanticPromptKind::PromptStart) => ScreenEvent::PromptStarted,
            Ok(SemanticPromptKind::OutputStart) => ScreenEvent::CommandStarted,
            // Ghostty's embedding API sent -1 for no code; Swift read every negative so.
            Ok(SemanticPromptKind::CommandEnd) => {
                ScreenEvent::CommandFinished(report.exit_code().filter(|code| *code >= 0))
            }
            _ => return,
        };
        self.events.push(event);
    }
}

impl effect::OnProgramStatus for Answers {
    fn on_program_status<'t>(
        &mut self,
        _terminal: &'t Terminal<'_>,
        report: effect::ProgramStatus<'t>,
    ) {
        // A state or kind a later libghostty adds is not one the session reads.
        let Some(state) = report.state().ok().and_then(program_state) else {
            return;
        };
        let text =
            |bytes: &[u8]| (!bytes.is_empty()).then(|| String::from_utf8_lossy(bytes).into_owned());
        self.events.push(ScreenEvent::ProgramStatus(ProgramStatus {
            state,
            blocked_reason: report.kind().ok().and_then(blocked_reason),
            record_id: text(report.id()),
            app: text(report.app()),
            message: text(report.message()).map(|message| bounded_message(&message)),
        }));
    }
}

fn program_state(state: ProgramStatusState) -> Option<ProgramState> {
    match state {
        ProgramStatusState::Idle => Some(ProgramState::Idle),
        ProgramStatusState::Working => Some(ProgramState::Working),
        ProgramStatusState::Done => Some(ProgramState::Done),
        ProgramStatusState::Blocked => Some(ProgramState::Blocked),
        ProgramStatusState::Error => Some(ProgramState::Failed),
        ProgramStatusState::Clear => Some(ProgramState::Clear),
        _ => None,
    }
}

fn blocked_reason(kind: ProgramStatusKind) -> Option<BlockedReason> {
    match kind {
        ProgramStatusKind::Permission => Some(BlockedReason::Permission),
        ProgramStatusKind::Question => Some(BlockedReason::Question),
        ProgramStatusKind::Auth => Some(BlockedReason::Auth),
        _ => None,
    }
}

pub(super) struct Screen {
    terminal: Terminal<'static>,
    size: TerminalSize,
    joins_graphemes: bool,
}

impl Screen {
    pub(super) fn new(size: TerminalSize) -> Result<Screen, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal_snapshot::allow_snapshots_of(&mut terminal)?;
        terminal
            .register_effects(Answers {
                replies: Vec::new(),
                size: report_size(size),
                color_scheme: None,
                color_reports: ColorReports::default(),
                enquiry_answer: String::new(),
                events: Vec::new(),
                clipboard: None,
                is_refusing: Rc::default(),
            })?
            .with_on_pty_write()?
            .with_on_size()?
            .with_on_bell()?
            .with_on_title_changed()?
            .with_on_pwd_changed()?
            .with_on_semantic_prompt()?
            .with_on_program_status()?
            .with_on_clipboard_read()?
            .with_on_clipboard_write()?
            .with_on_color_scheme()?
            .with_on_enquiry()?;
        let mut screen = Screen {
            terminal,
            size,
            joins_graphemes: false,
        };
        screen.resize(size)?;
        Ok(screen)
    }

    pub(super) fn size(&self) -> TerminalSize {
        self.size
    }

    /// Both screens, their scrollback and images.
    pub(super) fn memory(&self) -> Option<u64> {
        held_memory(&self.terminal)
    }

    /// One short step of it, as every session shares this thread; whether any is left.
    pub(super) fn compress_some_history(&mut self) -> bool {
        let step = self.terminal.compress(CompressionMode::Incremental);
        matches!(step, Ok(CompressionResult::Pending))
    }

    /// Parses the program's output; returns what it asked to be answered.
    pub(super) fn write(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.terminal.vt_write(bytes);
        self.answers()
            .map(|answers| mem::take(&mut answers.replies))
            .unwrap_or_default()
    }

    /// What the output written since the last call told the terminal.
    pub(super) fn take_events(&mut self) -> Vec<ScreenEvent> {
        self.answers()
            .map(|answers| mem::take(&mut answers.events))
            .unwrap_or_default()
    }

    /// What the output written since the last call asked of the clipboard.
    pub(super) fn take_clipboard_question(&mut self) -> Option<ClipboardQuestion> {
        self.answers()?.clipboard.take()
    }

    /// Returns what the program asked to be told as light turns to dark or
    /// back, if it did.
    pub(super) fn set_colors(&mut self, colors: &SessionColors) -> Result<Vec<u8>, Error> {
        let mut palette = Palette::default();
        for (slot, color) in palette.0.iter_mut().zip(&colors.palette) {
            *slot = rgb(*color);
        }
        self.terminal
            .set_default_fg_color(Some(rgb(colors.foreground)))?
            .set_default_bg_color(Some(rgb(colors.background)))?
            .set_default_cursor_color(Some(rgb(colors.cursor)))?
            .set_default_color_palette(Some(palette))?;
        let scheme = if colors.is_dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        };
        let before = self
            .answers()
            .and_then(|answers| answers.color_scheme.replace(scheme));
        let has_turned = before.is_some_and(|before| before != scheme);
        if !has_turned || !self.terminal.mode(Mode::COLOR_SCHEME_REPORT)? {
            return Ok(Vec::new());
        }
        let mut report = vec![0; COLOR_SCHEME_REPORT_LIMIT];
        let length = scheme.encode(&mut report)?;
        report.truncate(length);
        Ok(report)
    }

    pub(super) fn set_rules(&mut self, rules: &TerminalRules) -> Result<(), Error> {
        self.terminal
            .set_scrollback_max_bytes(Some(rules.scrollback_bytes.min(MOST_SCROLLBACK_BYTES)))?
            .set_scrollback_max_lines(rules.scrollback_lines)?
            .set_kitty_image_storage_limit(Some(rules.image_storage_limit.into()))?
            .set_title_report_enabled(rules.reports_title)?;
        // Only as it changes, since setting the default drops a program's own choice.
        if rules.joins_graphemes != self.joins_graphemes {
            self.terminal
                .set_default_mode(Mode::GRAPHEME_CLUSTER, rules.joins_graphemes)?;
            self.joins_graphemes = rules.joins_graphemes;
        }
        if let Some(answers) = self.answers() {
            answers.color_reports = rules.color_reports;
            answers.enquiry_answer.clone_from(&rules.enquiry_answer);
        }
        Ok(())
    }

    pub(super) fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.terminal
            .resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        if let Some(answers) = self.answers() {
            answers.size = report_size(size);
        }
        self.size = size;
        Ok(())
    }

    pub(super) fn snapshot(&mut self) -> Result<Vec<u8>, Error> {
        terminal_snapshot::taken_of(&mut self.terminal)
    }

    /// Registered when the screen is made, so never `None` in practice.
    fn answers(&mut self) -> Option<&mut Answers> {
        self.terminal.effect_handler_mut::<Answers>().ok()
    }
}

/// Longer than `ESC [ ? 997 ; 1 n`, the only report there is.
const COLOR_SCHEME_REPORT_LIMIT: usize = 32;

fn rgb([r, g, b]: [u8; 3]) -> Rgb {
    Rgb { r, g, b }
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
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;

    use super::*;

    fn size(columns: u16, rows: u16) -> TerminalSize {
        TerminalSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        }
    }

    #[test]
    fn a_cursor_position_query_is_answered_for_the_pty() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.write(b"ab");
        assert_eq!(screen.write(b"\x1b[6n"), b"\x1b[1;3R");
    }

    #[test]
    fn a_shells_marks_title_directory_and_bell_are_told_in_order() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.write(b"\x1b]133;A\x07$ \x1b]133;C\x07\x1b]2;make\x07\x07\x1b]133;D;2\x07");
        screen.write(b"\x1b]7;kitty-shell-cwd://h/tmp\x07\x1b]133;D\x07");
        assert_eq!(
            screen.take_events(),
            [
                ScreenEvent::PromptStarted,
                ScreenEvent::CommandStarted,
                ScreenEvent::Title("make".to_owned()),
                ScreenEvent::Bell,
                ScreenEvent::CommandFinished(Some(2)),
                ScreenEvent::Directory(b"kitty-shell-cwd://h/tmp".to_vec()),
                ScreenEvent::CommandFinished(None),
            ]
        );
        assert!(screen.take_events().is_empty());
    }

    #[test]
    fn a_negative_command_end_code_reads_as_no_code_as_swift_read_it() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.write(b"\x1b]133;D;-1\x07\x1b]133;D;-130\x07");
        assert_eq!(
            screen.take_events(),
            [
                ScreenEvent::CommandFinished(None),
                ScreenEvent::CommandFinished(None),
            ]
        );
    }

    #[test]
    fn a_program_status_query_is_answered_and_its_reports_are_told() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        assert!(
            screen
                .write(b"\x1b]7501;?\x1b\\")
                .starts_with(b"\x1b]7501;?:states=")
        );
        screen.write(b"\x1b]7501;state=working:app=claude-code:msg=QnVpbGRpbmc=\x1b\\");
        screen.write(b"\x1b]7501;state=blocked:kind=question:id=task1\x1b\\");
        screen.write(b"\x1bc");
        let working = ProgramStatus {
            app: Some("claude-code".to_owned()),
            message: Some("Building".to_owned()),
            ..ProgramStatus::new(ProgramState::Working)
        };
        let blocked = ProgramStatus {
            blocked_reason: Some(BlockedReason::Question),
            record_id: Some("task1".to_owned()),
            ..ProgramStatus::new(ProgramState::Blocked)
        };
        assert_eq!(
            screen.take_events(),
            [
                ScreenEvent::ProgramStatus(working),
                ScreenEvent::ProgramStatus(blocked),
                ScreenEvent::ProgramStatus(ProgramStatus::new(ProgramState::Clear)),
            ]
        );
    }

    #[test]
    fn a_resize_reaches_the_size_a_program_is_told() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.resize(size(30, 10)).unwrap();
        assert_eq!(screen.write(b"\x1b[18t"), b"\x1b[8;10;30t");
    }

    #[test]
    fn a_clipboard_request_is_kept_for_the_app_with_the_refusal_to_send_without_one() {
        let question = |output: &[u8]| {
            let mut screen = Screen::new(size(20, 4)).unwrap();
            let replies = screen.write(output);
            assert!(replies.is_empty(), "{replies:?}");
            let question = screen.take_clipboard_question().unwrap();
            assert_eq!(screen.take_clipboard_question(), None);
            (
                question.request.reads_contents,
                question.request.lists_types,
                String::from_utf8(question.refusal).unwrap(),
            )
        };
        let refused = |status: &str| status.to_owned();
        assert_eq!(
            question(b"\x1b]52;c;?\x07"),
            (true, false, refused("\x1b]52;c;\x07"))
        );
        assert_eq!(
            question(b"\x1b]5522;type=read:id=1;Lg==\x1b\\"),
            (
                false,
                true,
                refused("\x1b]5522;type=read:status=EPERM:id=1\x1b\\")
            )
        );
        assert_eq!(
            question(b"\x1b]52;c;aGk=\x07"),
            (false, false, String::new())
        );
    }

    #[test]
    fn replies_around_a_clipboard_request_still_go_to_the_program() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        let replies = screen.write(b"\x1b[6n\x1b]52;c;?\x07\x1b[5n");
        assert_eq!(replies, b"\x1b[1;1R\x1b[0n");
    }

    #[test]
    fn a_program_hears_its_title_and_an_enquirys_answer_only_where_the_user_set_them() {
        const ASKS: &[u8] = b"\x1b]2;name\x07\x1b[21t\x05";
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.set_rules(&TerminalRules::default()).unwrap();
        assert!(screen.write(ASKS).is_empty());

        let set = TerminalRules {
            reports_title: true,
            enquiry_answer: "here".to_owned(),
            ..TerminalRules::default()
        };
        screen.set_rules(&set).unwrap();

        assert_eq!(screen.write(ASKS), b"\x1b]lname\x1b\\here");
    }

    fn rows_kept(screen: &Screen) -> usize {
        screen.terminal.scrollback_rows().unwrap()
    }

    fn with_history(rules: &TerminalRules) -> Screen {
        let mut screen = Screen::new(size(80, 24)).unwrap();
        screen.set_rules(rules).unwrap();
        for line in 0..5000 {
            screen.write(format!("line {line}\r\n").as_bytes());
        }
        screen
    }

    #[test]
    fn the_history_kept_is_the_users_limit_and_follows_it_as_it_changes() {
        let mut screen = with_history(&TerminalRules::default());
        assert_eq!(rows_kept(&screen), 5000 - 23);

        let fewer = TerminalRules {
            scrollback_lines: Some(1000),
            ..TerminalRules::default()
        };
        screen.set_rules(&fewer).unwrap();
        assert!((1..2000).contains(&rows_kept(&screen)));

        let none = TerminalRules {
            scrollback_bytes: 0,
            ..TerminalRules::default()
        };
        screen.set_rules(&none).unwrap();
        assert_eq!(rows_kept(&screen), 0);
    }

    #[test]
    fn no_limit_keeps_what_a_reattach_can_still_bring_back() {
        let unlimited = TerminalRules {
            scrollback_bytes: usize::MAX,
            ..TerminalRules::default()
        };
        let screen = with_history(&unlimited);
        assert_eq!(rows_kept(&screen), 5000 - 23);
        assert_eq!(
            screen.terminal.scrollback_max_bytes().unwrap(),
            Some(MOST_SCROLLBACK_BYTES)
        );
    }

    #[test]
    fn a_compressed_history_holds_less_and_reads_the_same() {
        let mut screen = with_history(&TerminalRules::default());
        let before = screen.memory().unwrap();
        let snapshot = screen.snapshot().unwrap();

        while screen.compress_some_history() {}

        assert!(screen.memory().unwrap() < before / 3);
        assert_eq!(screen.snapshot().unwrap(), snapshot);
        assert!(screen.memory().unwrap() < before / 3);
    }

    /// One red pixel, asking to be told how it went.
    const RED_PIXEL: &[u8] = b"\x1b_Ga=T,f=24,s=1,v=1,i=7;/wAA\x1b\\";

    #[test]
    fn a_program_sending_an_image_is_told_it_arrived_unless_images_are_off() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.set_rules(&TerminalRules::default()).unwrap();
        assert_eq!(screen.write(RED_PIXEL), b"\x1b_Gi=7;OK\x1b\\");

        let off = TerminalRules {
            image_storage_limit: 0,
            ..TerminalRules::default()
        };
        screen.set_rules(&off).unwrap();

        assert!(screen.write(RED_PIXEL).is_empty());
    }

    #[test]
    fn an_image_over_the_storage_limit_is_refused() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        let tiny = TerminalRules {
            image_storage_limit: 2,
            ..TerminalRules::default()
        };
        screen.set_rules(&tiny).unwrap();

        let reply = String::from_utf8(screen.write(RED_PIXEL)).unwrap();

        assert!(reply.starts_with("\x1b_Gi=7;ENOMEM"), "{reply:?}");
    }

    #[test]
    fn an_image_named_by_a_file_or_shared_memory_is_refused_and_the_file_kept() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("tty-graphics-protocol.rgb");
        std::fs::write(&file, [0xff, 0, 0]).unwrap();
        let path = BASE64.encode(file.display().to_string());
        for medium in ["f", "t", "s"] {
            let mut screen = Screen::new(size(20, 4)).unwrap();
            screen.set_rules(&TerminalRules::default()).unwrap();

            let sent = format!("\x1b_Ga=T,t={medium},f=24,s=1,v=1,i=7;{path}\x1b\\");
            let reply = String::from_utf8(screen.write(sent.as_bytes())).unwrap();

            assert!(reply.contains("unsupported medium"), "{medium}: {reply:?}");
            assert!(file.exists());
        }
    }

    fn colors(is_dark: bool) -> SessionColors {
        SessionColors {
            is_dark,
            foreground: [1, 2, 3],
            background: [0x10, 0x20, 0x30],
            cursor: [7, 8, 9],
            palette: vec![[0xAA, 0xBB, 0xCC]],
        }
    }

    #[test]
    fn a_program_asking_for_colours_is_told_the_apps_and_nothing_before_it_says() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        assert!(screen.write(b"\x1b]11;?\x07\x1b[?996n").is_empty());

        screen.set_colors(&colors(false)).unwrap();

        assert_eq!(
            screen.write(b"\x1b]11;?\x07"),
            b"\x1b]11;rgb:1010/2020/3030\x07"
        );
        assert_eq!(
            screen.write(b"\x1b]4;0;?\x07"),
            b"\x1b]4;0;rgb:aaaa/bbbb/cccc\x07"
        );
        assert_eq!(screen.write(b"\x1b[?996n"), b"\x1b[?997;2n");
    }

    #[test]
    fn a_program_asking_where_the_cursor_is_is_told_a_joined_emoji_took_two_cells() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.set_rules(&TerminalRules::default()).unwrap();
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\x1b[6n";
        assert_eq!(screen.write(family.as_bytes()), b"\x1b[1;3R");
    }

    #[test]
    fn a_program_is_told_colours_in_the_bits_the_rules_give_or_not_at_all() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.set_colors(&colors(false)).unwrap();
        let mut told = |color_reports| {
            let rules = TerminalRules {
                color_reports,
                ..TerminalRules::default()
            };
            screen.set_rules(&rules).unwrap();
            String::from_utf8(screen.write(b"\x1b]11;?\x07\x1b[5n")).unwrap()
        };
        assert_eq!(
            told(ColorReports::EightBit),
            "\x1b]11;rgb:10/20/30\x07\x1b[0n"
        );
        assert_eq!(told(ColorReports::None), "\x1b[0n");
    }

    #[test]
    fn a_program_that_turned_joined_emoji_off_keeps_that_as_the_rules_are_sent_again() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        screen.set_rules(&TerminalRules::default()).unwrap();
        screen.write(b"\x1b[?2027l");
        screen.set_rules(&TerminalRules::default()).unwrap();
        assert_eq!(screen.write(b"\x1b[?2027$p"), b"\x1b[?2027;2$y");
    }

    #[test]
    fn a_turn_to_dark_is_reported_only_to_a_program_that_asked_to_hear() {
        let mut screen = Screen::new(size(20, 4)).unwrap();
        assert!(screen.set_colors(&colors(false)).unwrap().is_empty());
        assert!(screen.set_colors(&colors(true)).unwrap().is_empty());

        screen.write(b"\x1b[?2031h");

        assert_eq!(screen.set_colors(&colors(false)).unwrap(), b"\x1b[?997;2n");
        assert!(screen.set_colors(&colors(false)).unwrap().is_empty());
        assert_eq!(screen.set_colors(&colors(true)).unwrap(), b"\x1b[?997;1n");
    }
}
