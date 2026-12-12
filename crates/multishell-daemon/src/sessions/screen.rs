//! A session's terminal as the daemon keeps it: the truth an attaching app is
//! given, what answers the program's queries whatever the app is doing, and
//! what the shell says of itself through it.

mod clearing;

use std::mem;

use libghostty_vt::Terminal;
use libghostty_vt::effect::{
    self, ProgramStatusKind, ProgramStatusState, SemanticPrompt, SemanticPromptKind,
};
use libghostty_vt::error::Error;
use libghostty_vt::fmt::{Extras, Format, Formatter};
use libghostty_vt::report::SizeReportSize;

use super::agent_states::{BlockedReason, ProgramState, ProgramStatus};
use crate::control::bounded_message;
use crate::protocol::TerminalSize;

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
    events: Vec<ScreenEvent>,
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
}

impl Screen {
    pub(super) fn new(size: TerminalSize) -> Result<Screen, Error> {
        let mut terminal = Terminal::new(size.columns, size.rows)?;
        terminal
            .register_effects(Answers {
                replies: Vec::new(),
                size: report_size(size),
                events: Vec::new(),
            })?
            .with_on_pty_write()?
            .with_on_size()?
            .with_on_bell()?
            .with_on_title_changed()?
            .with_on_pwd_changed()?
            .with_on_semantic_prompt()?
            .with_on_program_status()?;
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

    pub(super) fn resize(&mut self, size: TerminalSize) -> Result<(), Error> {
        self.terminal
            .resize(size.columns, size.rows, size.cell_width, size.cell_height)?;
        if let Some(answers) = self.answers() {
            answers.size = report_size(size);
        }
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

    /// Registered when the screen is made, so never `None` in practice.
    fn answers(&mut self) -> Option<&mut Answers> {
        self.terminal.effect_handler_mut::<Answers>().ok()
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
}
