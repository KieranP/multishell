//! A session's state as a hook or the shell integration reports it, one JSON object a line on the
//! helper's socket. Fields are only ever added; see docs/design/agents/reports-and-hooks.md.

use std::str::FromStr;
use std::time::Duration;
use strum::{IntoStaticStr, VariantArray};

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use super::wire_uuid;
use super::worker_report::{WorkerPhase, WorkerReport};
use multishell_core::shared::command_word::CommandWord;
use multishell_core::shared::decoding::present_or_default;
use multishell_core::shared::json::socket_line;
use multishell_core::shared::text::truncated;

pub const REPORT_PROTOCOL_VERSION: u32 = 1;

/// More than a notification banner shows, and far inside what the socket carries.
const LONGEST_MESSAGE: usize = 500;
/// A week: longer than any command is timed, so a longer one is a writer's number.
const LONGEST_DURATION_SECONDS: f64 = 7.0 * 24.0 * 60.0 * 60.0;
/// macOS's PATH_MAX; a longer one is no directory a worktree could be.
const LONGEST_PATH_BYTES: usize = 1024;
/// Longer than any agent's id, and dropped rather than cut: a cut one names another.
pub(crate) const LONGEST_IDENTIFIER: usize = 128;
/// The places a roster holds and the shells a report names, or an agent never
/// ending its workers or a Stop naming thousands grows it for good.
pub(crate) const ROSTER_CAPACITY: usize = 64;
/// About what a roster holds, its places and the ids its overflow place
/// holds; a list this long may have been cut, and prunes nothing.
pub(crate) const LONGEST_WORKERS_OUT: usize = 1024;

/// What a report says of its session, as the helper's command line spells it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, IntoStaticStr, VariantArray,
)]
#[strum(serialize_all = "lowercase")]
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
    pub const ALL: &[Self] = Self::VARIANTS;

    /// What a foreground command's exit code says. A code above 128 is a
    /// signal, usually the user's own Ctrl+C, and is not a failure.
    pub fn finished(exit_code: Option<i32>) -> ReportedState {
        match exit_code {
            Some(code) if code != 0 && code <= 128 => ReportedState::Error,
            _ => ReportedState::Done,
        }
    }

    pub(crate) fn is_finished(self) -> bool {
        matches!(self, ReportedState::Done | ReportedState::Error)
    }
}

impl CommandWord for ReportedState {
    fn word(self) -> &'static str {
        self.into()
    }
}

/// What the shell integration, a hook or a script says of a pane, less each field with nothing
/// to say. Any process of the user's may write one, so what is read is bounded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct SessionStateReport {
    #[serde(
        rename = "v",
        default = "first_version",
        deserialize_with = "version_or_first"
    )]
    pub version: u32,
    pub state: ReportedState,
    /// From `MULTISHELL_PANE_ID` in the terminal's environment.
    #[serde(
        rename = "session",
        default,
        skip_serializing_if = "Option::is_none",
        with = "wire_uuid::optional"
    )]
    pub pane: Option<Uuid>,
    #[serde(rename = "cwd", default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<String>,
    /// The process the state is about, so its going can clear the state.
    #[serde(
        default,
        deserialize_with = "whole_number",
        skip_serializing_if = "Option::is_none"
    )]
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
    #[serde(
        rename = "shell",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub is_from_shell_integration: bool,
    /// Set where the report moves a dot and another about the same thing will
    /// raise the banner.
    #[serde(
        rename = "silent",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub is_silent: bool,
    /// Set on a notification that names no worker and may only announce a
    /// prompt a silent request raised; see agents/subagents.md.
    #[serde(
        rename = "announces",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub announces_raised_prompt: bool,
    /// What a helper from before named workers wrote: `1` started, `-1` ended.
    #[serde(rename = "subagents", default, skip_serializing_if = "Option::is_none")]
    pub legacy_worker_count: Option<i64>,
    /// A worker starting, calling a tool or ending.
    #[serde(rename = "subagent", default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<WorkerReport>,
    /// A worker or shell launched in the background, listed under its
    /// launcher from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launched: Option<WorkerReport>,
    /// A task the agent killed, drawn as failed with all it held.
    #[serde(rename = "killed", default, skip_serializing_if = "Option::is_none")]
    pub killed_task_id: Option<String>,
    /// Set on the prompt that starts a turn.
    #[serde(
        rename = "turn",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub starts_turn: bool,
    /// Set on an agent's session start.
    #[serde(
        rename = "start",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub starts_session: bool,
    /// The shells the agent left running at its Stop, by pid.
    #[serde(rename = "shells", default, skip_serializing_if = "Option::is_none")]
    pub background_shells: Option<Vec<i32>>,
    /// Set on a Stop from an agent that takes another turn when its work ends.
    #[serde(
        rename = "resumes",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub resumes_after_workers: bool,
    /// The agent's own id for the conversation, from one that runs a
    /// subagent as a conversation of its own.
    #[serde(
        rename = "conversation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub conversation_id: Option<String>,
    /// Everything a Stop says is still out, shells aside.
    #[serde(rename = "out", default, skip_serializing_if = "Option::is_none")]
    pub workers_out: Option<Vec<WorkerReport>>,
    /// Set on a Stop the agent takes another turn straight after.
    #[serde(
        rename = "follows",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub turn_follows: bool,
    /// Set where the agent waits on its own question though its message says
    /// permission; the app words it.
    #[serde(
        rename = "question",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub asks_question: bool,
    /// The agent's own id for the conversation at the pane, which a relaunch
    /// resumes by.
    #[serde(rename = "resumable", default, skip_serializing_if = "Option::is_none")]
    pub resumable_conversation_id: Option<String>,
    /// Set on an Idle the agent's background work outlives.
    #[serde(
        rename = "keeps",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub keeps_background_work: bool,
}

fn first_version() -> u32 {
    REPORT_PROTOCOL_VERSION
}

fn version_or_first<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    Ok(whole_number(deserializer)?.unwrap_or_else(first_version))
}

/// `None` for a `null`. A script's JSON writer may put a whole number as `1.0`.
fn whole_number<'de, D: Deserializer<'de>, T: FromStr>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    let Some(number) = Option::<serde_json::Number>::deserialize(deserializer)? else {
        return Ok(None);
    };
    let written = number.to_string();
    let whole = written.strip_suffix(".0").unwrap_or(&written);
    match whole.parse() {
        Ok(whole) => Ok(Some(whole)),
        Err(_) => Err(D::Error::custom(format!("{written} is no whole number"))),
    }
}

impl SessionStateReport {
    pub fn new(state: ReportedState) -> SessionStateReport {
        SessionStateReport {
            version: REPORT_PROTOCOL_VERSION,
            state,
            pane: None,
            working_directory: None,
            pid: None,
            message: None,
            duration: None,
            agent_id: None,
            command: None,
            is_from_shell_integration: false,
            is_silent: false,
            announces_raised_prompt: false,
            legacy_worker_count: None,
            worker: None,
            launched: None,
            killed_task_id: None,
            starts_turn: false,
            starts_session: false,
            background_shells: None,
            resumes_after_workers: false,
            conversation_id: None,
            workers_out: None,
            turn_follows: false,
            asks_question: false,
            resumable_conversation_id: None,
            keeps_background_work: false,
        }
    }

    /// The roster change the report carries, an older helper's count read as
    /// an unnamed worker starting or ending.
    pub(crate) fn worker_change(&self) -> Option<WorkerReport> {
        if let Some(worker) = &self.worker {
            return Some(worker.clone());
        }
        match self.legacy_worker_count {
            Some(count) if count > 0 => Some(WorkerReport::new(
                WorkerReport::ANONYMOUS_ID,
                WorkerPhase::Started,
            )),
            Some(count) if count < 0 => Some(WorkerReport::new(
                WorkerReport::ANONYMOUS_ID,
                WorkerPhase::Ended,
            )),
            _ => None,
        }
    }

    /// A Stop from an agent that takes another turn when a shell exits, naming nothing out: one
    /// may have gone unnoticed. See docs/design/agents/background-work.md.
    pub(crate) fn may_have_unswept_shells(&self) -> bool {
        self.state == ReportedState::Done
            && self.resumes_after_workers
            && self.workers_out.is_none()
    }

    /// How long the finished command ran.
    pub(crate) fn run_time(&self) -> Option<Duration> {
        Duration::try_from_secs_f64(self.duration?).ok()
    }

    /// The list of workers out, `None` where it may have been cut at the cap.
    pub(crate) fn complete_workers_out(&self) -> Option<&[WorkerReport]> {
        self.workers_out
            .as_deref()
            .filter(|out| out.len() < LONGEST_WORKERS_OUT)
    }

    /// `None` for anything that is not one well-formed report.
    pub fn parse(line: &str) -> Option<SessionStateReport> {
        serde_json::from_str(line).ok()
    }

    pub fn encoded_line(&self) -> serde_json::Result<String> {
        socket_line(&self.clone().bounded())
    }

    /// Each field kept within what a report may say.
    fn bounded(mut self) -> SessionStateReport {
        self.working_directory = self
            .working_directory
            .filter(|path| path.len() <= LONGEST_PATH_BYTES);
        self.message = self
            .message
            .map(|message| truncated(&message, LONGEST_MESSAGE));
        self.duration = self.duration.filter(|seconds| {
            seconds.is_finite() && (0.0..=LONGEST_DURATION_SECONDS).contains(seconds)
        });
        self.agent_id = self.agent_id.and_then(bounded_identifier);
        self.command = self.command.as_deref().and_then(bounded_program_name);
        // An app reading only the count would add a worker per tool call.
        if let Some(worker) = &self.worker {
            self.legacy_worker_count = match worker.phase {
                WorkerPhase::Started => Some(1),
                WorkerPhase::Ended => Some(-1),
                WorkerPhase::Working => None,
            };
        }
        self.worker = self.worker.map(WorkerReport::bounded);
        self.launched = self
            .launched
            .map(WorkerReport::bounded)
            .filter(|it| !it.is_anonymous());
        self.killed_task_id = self.killed_task_id.and_then(bounded_identifier);
        self.background_shells = self
            .background_shells
            .map(|pids| pids.into_iter().take(ROSTER_CAPACITY).collect());
        self.conversation_id = self.conversation_id.and_then(bounded_identifier);
        self.workers_out = self.workers_out.map(|list| {
            list.into_iter()
                .map(WorkerReport::bounded)
                .filter(|it| !it.is_anonymous())
                .take(LONGEST_WORKERS_OUT)
                .collect()
        });
        self.resumable_conversation_id = self
            .resumable_conversation_id
            .and_then(resumable_conversation);
        self
    }
}

impl Serialize for SessionStateReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SessionStateReport::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for SessionStateReport {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<SessionStateReport, D::Error> {
        SessionStateReport::deserialize(deserializer).map(SessionStateReport::bounded)
    }
}

/// A message another source sends, as OSC 7501's, cut as a report's is.
pub(crate) fn bounded_message(message: &str) -> String {
    truncated(message, LONGEST_MESSAGE)
}

pub(super) fn bounded_identifier(id: impl AsRef<str> + Into<String>) -> Option<String> {
    let count = id.as_ref().chars().count();
    (count > 0 && count <= LONGEST_IDENTIFIER).then(|| id.into())
}

/// Letters, digits and `-_.` alone, and no leading dash: it goes on the
/// agent's command line, where it must not read as a flag.
fn resumable_conversation(id: String) -> Option<String> {
    let id = bounded_identifier(id)?;
    let is_plain = id
        .chars()
        .all(|it| it.is_ascii_alphanumeric() || matches!(it, '-' | '_' | '.'));
    (is_plain && !id.starts_with('-')).then_some(id)
}

/// The first word without its path: the reader's rule, any process being able to write a line.
fn bounded_program_name(command: &str) -> Option<String> {
    let word = command.split_whitespace().next()?;
    let name = word.split('/').rfind(|part| !part.is_empty())?;
    bounded_identifier(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_report_is_written_as_one_sorted_line_and_reads_back() {
        let mut report = SessionStateReport::new(ReportedState::Running);
        report.pane = Some(Uuid::from_u128(0xAB));
        report.working_directory = Some("/w/x".to_owned());
        report.pid = Some(42);
        report.command = Some("claude".to_owned());
        report.is_from_shell_integration = true;
        assert_eq!(
            report.encoded_line().unwrap(),
            "{\"command\":\"claude\",\"cwd\":\"/w/x\",\"pid\":42,\
             \"session\":\"00000000-0000-0000-0000-0000000000AB\",\"shell\":true,\
             \"state\":\"running\",\"v\":1}\n"
        );
        assert_eq!(
            SessionStateReport::parse(&report.encoded_line().unwrap()),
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
            report.pane,
            Some(Uuid::from_u128(0xE621_E1F8_C36C_495A_93FC_0C24_7A3E_6E5F))
        );
        assert_eq!(report.duration, Some(1.25));
        assert!(report.is_from_shell_integration);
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
    fn a_null_reads_as_the_field_left_out() {
        let optional = [
            "v",
            "session",
            "cwd",
            "pid",
            "message",
            "duration",
            "agent",
            "command",
            "shell",
            "silent",
            "announces",
            "subagents",
            "subagent",
            "launched",
            "killed",
            "turn",
            "start",
            "shells",
            "resumes",
            "conversation",
            "out",
            "follows",
            "question",
            "resumable",
            "keeps",
        ];
        for field in optional {
            let line = serde_json::json!({ "state": "done", field: null }).to_string();
            assert_eq!(
                SessionStateReport::parse(&line),
                Some(SessionStateReport::new(ReportedState::Done)),
                "{field}"
            );
        }
    }

    #[test]
    fn a_version_or_pid_written_with_a_point_reads_where_it_is_whole() {
        let parse = |fields: &str| {
            let line = format!(r#"{{"state":"done",{fields}}}"#);
            SessionStateReport::parse(&line).map(|it| (it.version, it.pid))
        };
        assert_eq!(parse(r#""v":1.0,"pid":42.0"#), Some((1, Some(42))));
        for wrong in [
            r#""v":1.5"#,
            r#""v":-1.0"#,
            r#""v":"1""#,
            r#""pid":42.5"#,
            r#""pid":1e300"#,
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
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

        let line = report.encoded_line().unwrap();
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
    fn a_full_report_round_trips_on_one_line() {
        let mut report = SessionStateReport::new(ReportedState::Attention);
        report.pane = Some(Uuid::from_u128(7));
        report.working_directory = Some("/w/repo".to_owned());
        report.pid = Some(4242);
        report.message = Some("Needs permission".to_owned());
        report.duration = Some(12.5);
        report.agent_id = Some("claude".to_owned());
        report.is_silent = true;
        report.asks_question = true;
        let line = report.encoded_line().unwrap();
        assert!(line.ends_with('\n') && !line.trim_end().contains('\n'));
        assert_eq!(SessionStateReport::parse(&line), Some(report));
    }

    #[test]
    fn a_resumable_conversation_is_kept_only_where_it_cannot_read_as_a_flag() {
        let kept = |id: &str| {
            let mut report = SessionStateReport::new(ReportedState::Running);
            report.resumable_conversation_id = Some(id.to_owned());
            report.bounded().resumable_conversation_id
        };
        let uuid = "0cb916d2-4a1e-4b9f-9c1d-6f2e1a3b5c7d";
        assert_eq!(kept(uuid).as_deref(), Some(uuid));
        for refused in ["--dangerously-skip-permissions", "a b", "a;rm"] {
            assert_eq!(kept(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_silent_report_carries_its_flag_and_an_ordinary_one_leaves_it_out() {
        let mut silent = SessionStateReport::new(ReportedState::Attention);
        silent.is_silent = true;
        assert!(silent.encoded_line().unwrap().contains("\"silent\":true"));
        assert!(
            !SessionStateReport::new(ReportedState::Attention)
                .encoded_line()
                .unwrap()
                .contains("silent")
        );
    }

    #[test]
    fn a_worker_writes_the_count_an_older_app_reads_and_a_tool_call_writes_none() {
        let mut started = SessionStateReport::new(ReportedState::Running);
        started.worker = Some(WorkerReport::new("a", WorkerPhase::Started));
        assert!(started.encoded_line().unwrap().contains("\"subagents\":1"));
        let mut working = SessionStateReport::new(ReportedState::Running);
        working.worker = Some(WorkerReport::new("a", WorkerPhase::Working));
        assert!(!working.encoded_line().unwrap().contains("subagents"));
        let legacy = SessionStateReport::parse(r#"{"state":"running","subagents":-1}"#).unwrap();
        assert_eq!(
            legacy.worker_change(),
            Some(WorkerReport::new("", WorkerPhase::Ended))
        );
    }

    #[test]
    fn a_stop_names_as_many_workers_out_as_a_roster_holds_and_only_named_ones() {
        let mut report = SessionStateReport::new(ReportedState::Done);
        report.workers_out = Some(
            (0..LONGEST_WORKERS_OUT + 5)
                .map(|it| WorkerReport::new(&format!("w{it}"), WorkerPhase::Started))
                .chain([WorkerReport::new("", WorkerPhase::Started)])
                .collect(),
        );
        report.background_shells = Some((0..100).collect());
        let bounded = report.bounded();
        assert_eq!(
            bounded.workers_out.as_ref().unwrap().len(),
            LONGEST_WORKERS_OUT
        );
        assert_eq!(bounded.complete_workers_out(), None);
        assert_eq!(bounded.background_shells.unwrap().len(), ROSTER_CAPACITY);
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
        for &state in ReportedState::ALL {
            assert_eq!(ReportedState::from_word(state.word()), Some(state));
        }
    }
}
