//! A session's state as a hook or the shell integration reports it, one JSON
//! object a line on the helper's socket. Fields are only ever added; see
//! Docs/design/agents/reports-and-hooks.md.

use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use super::wire_uuid;
use multishell_core::shared::json::socket_line;

pub const REPORT_PROTOCOL_VERSION: u32 = 1;

/// More than a notification banner shows, and far inside what the socket carries.
const LONGEST_MESSAGE: usize = 500;
/// A week: longer than any command is timed, so a longer one is a writer's number.
const LONGEST_DURATION_SECONDS: f64 = 7.0 * 24.0 * 60.0 * 60.0;
/// macOS's PATH_MAX; a longer one is no directory a worktree could be.
const LONGEST_PATH_BYTES: usize = 1024;
/// Longer than any agent's id, and dropped rather than cut: a cut one names another.
const LONGEST_IDENTIFIER: usize = 128;

/// What a report says of its session, as the helper's command line spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportedState {
    /// No state; reported only to clear one.
    Idle,
    Running,
    /// Waiting for the user.
    Attention,
    Done,
    Error,
}

impl ReportedState {
    /// In the order the helper's usage lists them.
    pub const ALL: [ReportedState; 5] = [
        ReportedState::Idle,
        ReportedState::Running,
        ReportedState::Attention,
        ReportedState::Done,
        ReportedState::Error,
    ];

    pub fn word(self) -> &'static str {
        match self {
            ReportedState::Idle => "idle",
            ReportedState::Running => "running",
            ReportedState::Attention => "attention",
            ReportedState::Done => "done",
            ReportedState::Error => "error",
        }
    }

    pub fn from_word(word: &str) -> Option<ReportedState> {
        ReportedState::ALL.into_iter().find(|it| it.word() == word)
    }

    /// What a foreground command's exit code says. A code above 128 is a
    /// signal, usually the user's own Ctrl+C, and is not a failure.
    pub fn finished(exit_code: Option<i32>) -> ReportedState {
        match exit_code {
            Some(code) if code != 0 && code <= 128 => ReportedState::Error,
            _ => ReportedState::Done,
        }
    }
}

/// The fields the shell integration and `multishell state` send now; the
/// agents' own (workers, turns, conversations) join with agents.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStateReport {
    #[serde(rename = "v", default = "first_version")]
    pub version: u32,
    pub state: ReportedState,
    /// The pane, from `MULTISHELL_PANE_ID` in the terminal's environment.
    #[serde(
        rename = "session",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub session: Option<Uuid>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<String>,
    /// The process the state is about, so its going can clear the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// How long the finished command ran, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Which agent the report came from, by catalogue id.
    #[serde(rename = "agent", default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// The first word of the command a shell just started, without its path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Set on the reports the shell integration sends.
    #[serde(rename = "shell", default, skip_serializing_if = "Option::is_none")]
    pub is_from_shell_integration: Option<bool>,
}

fn first_version() -> u32 {
    REPORT_PROTOCOL_VERSION
}

impl SessionStateReport {
    pub fn new(state: ReportedState) -> SessionStateReport {
        SessionStateReport {
            version: REPORT_PROTOCOL_VERSION,
            state,
            session: None,
            working_directory: None,
            pid: None,
            message: None,
            duration: None,
            agent_id: None,
            command: None,
            is_from_shell_integration: None,
        }
    }

    /// `None` for anything that is not one well-formed report. Any process of
    /// the user's may write a line, so what is read is capped as what is sent.
    pub fn parse(line: &str) -> Option<SessionStateReport> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        serde_json::from_str::<SessionStateReport>(trimmed)
            .ok()
            .map(SessionStateReport::bounded)
    }

    pub fn encoded_line(&self) -> String {
        socket_line(&self.clone().bounded()).expect("a report is plain data")
    }

    /// Each field kept within what a report may say.
    pub fn bounded(mut self) -> SessionStateReport {
        self.working_directory = self
            .working_directory
            .filter(|path| path.len() <= LONGEST_PATH_BYTES);
        self.message = self.message.map(|message| truncated(&message));
        self.duration = self.duration.filter(|seconds| {
            seconds.is_finite() && (0.0..=LONGEST_DURATION_SECONDS).contains(seconds)
        });
        self.agent_id = self.agent_id.and_then(bounded_identifier);
        self.command = self.command.as_deref().and_then(command_word);
        self
    }
}

fn truncated(message: &str) -> String {
    let mut characters = message.graphemes(true);
    let kept: String = characters.by_ref().take(LONGEST_MESSAGE).collect();
    if characters.next().is_some() {
        kept + "…"
    } else {
        kept
    }
}

fn bounded_identifier(id: String) -> Option<String> {
    let count = id.graphemes(true).count();
    (count > 0 && count <= LONGEST_IDENTIFIER).then_some(id)
}

/// The first word without its path: the reader's rule, any process being able to write a line.
fn command_word(command: &str) -> Option<String> {
    let word = command.split_whitespace().next()?;
    let name = word.split('/').rfind(|part| !part.is_empty())?;
    bounded_identifier(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_report_is_written_as_the_swift_helper_wrote_it() {
        let mut report = SessionStateReport::new(ReportedState::Running);
        report.session = Some(Uuid::from_u128(0xAB));
        report.working_directory = Some("/w/x".to_owned());
        report.pid = Some(42);
        report.command = Some("claude".to_owned());
        report.is_from_shell_integration = Some(true);
        assert_eq!(
            report.encoded_line(),
            "{\"command\":\"claude\",\"cwd\":\"/w/x\",\"pid\":42,\
             \"session\":\"00000000-0000-0000-0000-0000000000AB\",\"shell\":true,\
             \"state\":\"running\",\"v\":1}\n"
        );
        assert_eq!(
            SessionStateReport::parse(&report.encoded_line()),
            Some(report)
        );
    }

    #[test]
    fn the_shell_scripts_own_lines_read_as_reports() {
        let line = "{\"v\":1,\"state\":\"error\",\"session\":\"e621e1f8-c36c-495a-93fc-0c247a3e6e5f\",\
                    \"cwd\":\"/tmp\",\"shell\":true,\"duration\":1.250}";
        let report = SessionStateReport::parse(line).unwrap();
        assert_eq!(report.state, ReportedState::Error);
        assert_eq!(
            report.session,
            Some(Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F))
        );
        assert_eq!(report.duration, Some(1.25));
        assert_eq!(report.is_from_shell_integration, Some(true));
    }

    #[test]
    fn a_report_without_a_version_is_the_first_and_unknown_fields_are_passed_over() {
        let report =
            SessionStateReport::parse(r#"{"state":"done","subagent":{"id":"a","phase":"ended"}}"#)
                .unwrap();
        assert_eq!(report.version, 1);
        assert_eq!(report.state, ReportedState::Done);
    }

    #[test]
    fn a_line_that_is_not_one_report_is_nothing() {
        for line in [
            "",
            "   ",
            "hello",
            r#"{"state":"sleeping"}"#,
            r#"{"state":"done","session":"not-a-uuid"}"#,
            r#"{"request":{"info":{}},"v":1}"#,
        ] {
            assert_eq!(SessionStateReport::parse(line), None, "{line}");
        }
    }

    #[test]
    fn what_a_report_says_is_capped_as_it_is_read() {
        let long_path = format!("/{}", "a".repeat(LONGEST_PATH_BYTES));
        let line = serde_json::json!({
            "state": "attention",
            "cwd": long_path,
            "message": "é".repeat(LONGEST_MESSAGE + 1),
            "duration": -1.0,
            "agent": "",
            "command": "  /usr/local/bin/claude --resume",
        })
        .to_string();
        let report = SessionStateReport::parse(&line).unwrap();
        assert_eq!(report.working_directory, None);
        assert_eq!(
            report.message,
            Some(format!("{}…", "é".repeat(LONGEST_MESSAGE)))
        );
        assert_eq!(report.duration, None);
        assert_eq!(report.agent_id, None);
        assert_eq!(report.command.as_deref(), Some("claude"));
    }

    #[test]
    fn a_very_long_message_is_trimmed_so_its_line_still_fits_and_a_short_one_is_left_alone() {
        let mut report = SessionStateReport::new(ReportedState::Attention);
        report.working_directory = Some("d".repeat(900));
        report.message = Some("x".repeat(200_000));

        let line = report.encoded_line();
        let sent = SessionStateReport::parse(&line).unwrap();

        assert!(line.len() < 64 * 1024, "{}", line.len());
        let message = sent.message.unwrap();
        assert_eq!(message.chars().count(), LONGEST_MESSAGE + 1);
        assert!(message.ends_with('…'));
        let mut short = SessionStateReport::new(ReportedState::Attention);
        short.message = Some("Allow rm -rf?".to_owned());
        assert_eq!(short.bounded().message.as_deref(), Some("Allow rm -rf?"));
    }

    #[test]
    fn an_agent_or_command_longer_than_any_agents_id_is_dropped_coming_off_the_channel() {
        let long = "c".repeat(12_000);
        let line = serde_json::json!({"state": "running", "agent": long, "command": long});

        let report = SessionStateReport::parse(&line.to_string()).unwrap();

        assert_eq!(report.agent_id, None);
        assert_eq!(report.command, None);
    }

    #[test]
    fn a_command_is_cut_to_its_first_word_without_its_path_or_dropped_entirely() {
        let command_of = |written: &str| {
            let line = serde_json::json!({"state": "running", "command": written});
            SessionStateReport::parse(&line.to_string())
                .unwrap()
                .command
        };
        assert_eq!(
            command_of("/opt/bin/codex --resume").as_deref(),
            Some("codex")
        );
        assert_eq!(command_of("/opt/bin/").as_deref(), Some("bin"));
        for written in ["/", "//", "   ", ""] {
            assert_eq!(command_of(written), None, "[{written}]");
        }
    }

    #[test]
    fn a_duration_past_a_week_or_not_finite_is_dropped() {
        for seconds in [LONGEST_DURATION_SECONDS + 1.0, f64::INFINITY, f64::NAN] {
            let mut report = SessionStateReport::new(ReportedState::Done);
            report.duration = Some(seconds);
            assert_eq!(report.bounded().duration, None, "{seconds}");
        }
    }

    #[test]
    fn exit_codes_become_done_or_error_and_signals_are_not_failures() {
        assert_eq!(ReportedState::finished(Some(0)), ReportedState::Done);
        assert_eq!(ReportedState::finished(None), ReportedState::Done);
        assert_eq!(ReportedState::finished(Some(1)), ReportedState::Error);
        assert_eq!(ReportedState::finished(Some(128)), ReportedState::Error);
        assert_eq!(ReportedState::finished(Some(130)), ReportedState::Done);
        for state in ReportedState::ALL {
            assert_eq!(ReportedState::from_word(state.word()), Some(state));
        }
    }
}
