//! What a program's queries are answered with, and what its output told, gathered as libghostty
//! parses it.

use std::cell::Cell;
use std::rc::Rc;

use libghostty_vt::Terminal;
use libghostty_vt::effect::{
    self, ClipboardReadError, ClipboardWriteError, ProgramStatusKind, ProgramStatusState,
    SemanticPrompt, SemanticPromptKind,
};
use libghostty_vt::report::{ColorScheme, SizeReportSize};
use multishell_core::shared::terminal::{ColorReports, TerminalSize};

use super::{ScreenEvent, color_reports, visibility};
use crate::control::bounded_message;
use crate::protocol::ClipboardRequest;
use crate::sessions::agent_states::{BlockedReason, ProgramState, ProgramStatus};
use crate::sessions::terminal_identity;

/// What libghostty asks of its host while it parses, gathered for the session.
pub(super) struct Answers {
    /// Replies to the program's queries, bound for the pty.
    pub(super) replies: Vec<u8>,
    pub(super) size: SizeReportSize,
    /// `None` until the app says, and then no program is told any.
    pub(super) color_scheme: Option<ColorScheme>,
    pub(super) color_reports: ColorReports,
    pub(super) enquiry_answer: String,
    pub(super) takes_clipboard_writes: bool,
    pub(super) is_visible: bool,
    pub(super) events: Vec<ScreenEvent>,
    pub(super) clipboard: Option<ClipboardQuestion>,
    /// Shared, as libghostty writes a read's refusal from inside the call that makes it.
    is_refusing: Rc<Cell<bool>>,
}

/// Ghostty ignores a title this long or longer.
const TITLE_BYTE_LIMIT: usize = 256;

/// How libghostty tells a kitty program its write was refused, once the call
/// that refused it is over. Its own refusals, of one too big, say another word.
const REFUSED_WRITE: &[u8] = b"\x1b]5522;type=write:status=EPERM";

/// What the program asked of the clipboard, and the refusal it is sent where
/// no app is there to answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::sessions) struct ClipboardQuestion {
    pub(in crate::sessions) request: ClipboardRequest,
    pub(in crate::sessions) refusal: Vec<u8>,
}

impl Answers {
    pub(super) fn at(size: TerminalSize) -> Answers {
        Answers {
            replies: Vec::new(),
            size: report_size(size),
            color_scheme: None,
            color_reports: ColorReports::default(),
            enquiry_answer: String::new(),
            takes_clipboard_writes: true,
            is_visible: true,
            events: Vec::new(),
            clipboard: None,
            is_refusing: Rc::default(),
        }
    }
}

impl effect::OnPtyWrite for Answers {
    fn on_pty_write(&mut self, _terminal: &Terminal<'_>, data: &[u8]) {
        if self.is_refusing.get() || data.starts_with(REFUSED_WRITE) {
            let question = self.clipboard.get_or_insert_default();
            question.refusal.extend_from_slice(data);
        } else {
            let data = visibility::told(data, self.is_visible);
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
        write.reply(Err(ClipboardWriteError::Denied)).finish()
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

impl effect::OnDeviceAttributes for Answers {
    fn on_device_attributes(
        &mut self,
        _terminal: &Terminal<'_>,
    ) -> Option<effect::DeviceAttributes> {
        Some(terminal_identity::device_attributes(
            self.takes_clipboard_writes,
        ))
    }
}

impl effect::OnXtversion for Answers {
    fn on_xtversion<'t>(&mut self, _terminal: &'t Terminal<'_>) -> Option<&'t [u8]> {
        Some(terminal_identity::NAME_AND_VERSION.as_bytes())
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
        if title.len() >= TITLE_BYTE_LIMIT {
            return;
        }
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
            Ok(SemanticPromptKind::CommandEnd) => {
                ScreenEvent::CommandFinished(report.exit_code().map(as_exit_status))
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

/// As Ghostty reads one no process can exit with: a failure.
fn as_exit_status(code: i32) -> i32 {
    u8::try_from(code).map_or(1, i32::from)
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

pub(super) fn report_size(size: TerminalSize) -> SizeReportSize {
    SizeReportSize {
        rows: size.rows,
        columns: size.columns,
        cell_width: size.cell_width,
        cell_height: size.cell_height,
    }
}
