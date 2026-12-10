//! The reports hooks and the shell integration send: `state`, and the
//! `command-started` and `command-finished` a shell's hooks run.

use std::path::PathBuf;
use std::time::Duration;

use multishell_daemon::StatePaths;
use multishell_daemon::control::{ReportedState, SessionStateReport, wire_uuid};
use multishell_daemon::helper_socket::{SocketError, send};

use crate::Environment;
use crate::command_options::CommandOptions;
use crate::usage_error::{Failure, Outcome, UsageError};

pub(crate) const STATE: &str = "state";
pub(crate) const COMMAND_STARTED: &str = "command-started";
pub(crate) const COMMAND_FINISHED: &str = "command-finished";
/// The pane a report is about, which the app sets in each pane's environment.
const PANE_ID_VARIABLE: &str = "MULTISHELL_PANE_ID";
/// Where the pane's app listens, which the app sets in each pane's environment.
const SOCKET_VARIABLE: &str = "MULTISHELL_SOCKET";
const WORKTREE_PATH_VARIABLE: &str = "MULTISHELL_WORKTREE_PATH";
/// Under the three or five seconds an agent gives a hook, and short of a prompt
/// waiting on an app that has stopped reading.
const REPORT_TIMEOUT: Duration = Duration::from_secs(2);
/// The last eight are the agents' workers and turns, read and not yet sent:
/// a hook passing them must still report its state.
const STATE_OPTIONS: [&str; 14] = [
    "session",
    "cwd",
    "pid",
    "message",
    "agent",
    "shell",
    "subagent",
    "subagent-phase",
    "subagent-type",
    "subagent-parent",
    "subagent-wakes",
    "new-turn",
    "resumes",
    "out",
];

pub(crate) fn state_list() -> String {
    ReportedState::ALL.map(ReportedState::word).join(", ")
}

pub(crate) fn run_state(arguments: &[String], environment: &Environment) -> Outcome {
    let state = arguments
        .first()
        .and_then(|word| ReportedState::from_word(word))
        .ok_or_else(|| UsageError::new(format!("state needs one of: {}", state_list()), STATE))?;
    let options = CommandOptions::parse(&arguments[1..], &STATE_OPTIONS, &[], STATE)?;
    let mut report = SessionStateReport::new(state);
    report.session = session_id(
        options
            .get("session")
            .or(environment.get(PANE_ID_VARIABLE).map(String::as_str)),
    );
    report.working_directory = options
        .get("cwd")
        .map(str::to_owned)
        .or_else(|| environment.get(WORKTREE_PATH_VARIABLE).cloned())
        .or_else(current_directory);
    report.pid = options.int32("pid")?;
    report.message = options.get("message").map(str::to_owned);
    report.agent_id = options.get("agent").map(str::to_owned);
    report.is_from_shell_integration = options.only_if_true("shell");
    send_report(&report, environment)
        .map(|()| 0)
        .map_err(|error| Failure::Said(format!("could not reach Multishell: {error}")))
}

/// For a preexec hook. The pid is the shell's, so a shell that exits
/// mid-command clears its Working.
pub(crate) fn run_command_started(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["pid", "command"], &[], COMMAND_STARTED)?;
    report_command_started(options.int32("pid")?, options.get("command"), environment);
    Ok(0)
}

/// From the command line or a relayed line alike.
pub(crate) fn report_command_started(
    shell_pid: Option<i32>,
    command: Option<&str>,
    environment: &Environment,
) {
    let mut report = shell_report(ReportedState::Running, environment);
    report.pid = shell_pid;
    report.command = command.map(str::to_owned);
    // A shell hook must never make the prompt print an error.
    let _unreported = send_report(&report, environment);
}

/// For a precmd hook: done when the code is 0 or a signal, failed otherwise.
pub(crate) fn run_command_finished(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["exit", "duration"], &[], COMMAND_FINISHED)?;
    let exit_code = options.int32("exit")?.ok_or_else(|| {
        UsageError::new(
            format!("{COMMAND_FINISHED} needs --exit N"),
            COMMAND_FINISHED,
        )
    })?;
    report_command_finished(Some(exit_code), options.double("duration")?, environment);
    Ok(0)
}

/// From the command line or a relayed line alike.
pub(crate) fn report_command_finished(
    exit_code: Option<i32>,
    duration: Option<f64>,
    environment: &Environment,
) {
    let mut report = shell_report(ReportedState::finished(exit_code), environment);
    report.duration = duration;
    let _unreported = send_report(&report, environment);
}

/// Marked as the shell's own, which is what may take an agent's mark back.
fn shell_report(state: ReportedState, environment: &Environment) -> SessionStateReport {
    let mut report = SessionStateReport::new(state);
    report.session = session_id(environment.get(PANE_ID_VARIABLE).map(String::as_str));
    report.working_directory = environment.get(WORKTREE_PATH_VARIABLE).cloned();
    report.is_from_shell_integration = Some(true);
    report
}

/// The pane the helper runs in, as the app named it in the pane's environment.
pub(crate) fn calling_pane(environment: &crate::Environment) -> Option<uuid::Uuid> {
    session_id(environment.get(PANE_ID_VARIABLE).map(String::as_str))
}

/// Not a UUID is no pane; the report still reaches the worktree by its directory.
fn session_id(text: Option<&str>) -> Option<uuid::Uuid> {
    text.and_then(wire_uuid::parse)
}

fn current_directory() -> Option<String> {
    std::env::current_dir()
        .ok()
        .map(|path| path.display().to_string())
}

/// To the pane's own app where the pane names one, else to this build's.
fn send_report(report: &SessionStateReport, environment: &Environment) -> Result<(), String> {
    let socket = environment
        .get(SOCKET_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| StatePaths::for_this_build().map(|paths| paths.socket_file()))
        .ok_or_else(|| "no home folder to find its socket in".to_owned())?;
    send(&report.encoded_line(), &socket, Some(REPORT_TIMEOUT))
        .map_err(|error: SocketError| error.to_string())
}
