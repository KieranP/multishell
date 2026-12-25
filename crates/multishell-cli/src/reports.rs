//! The reports hooks and the shell integration send: `state`, and the
//! `command-started` and `command-finished` a shell's hooks run.

use std::path::PathBuf;
use std::time::Duration;

use multishell_core::integrations::pane_variables;
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_daemon::control::{
    ReportedState, SessionStateReport, WorkerPhase, WorkerReport, wire_uuid,
};
use multishell_daemon::helper_socket::{MAX_LINE_LEN, send};
use multishell_daemon::{StatePaths, agent_hooks};
use uuid::Uuid;

use crate::Environment;
use crate::command_options::CommandOptions;
use crate::outcome::{Failure, Outcome, UsageError};

pub(crate) const STATE: &str = "state";
pub(crate) const COMMAND_STARTED: &str = "command-started";
pub(crate) const COMMAND_FINISHED: &str = "command-finished";
/// Under the three or five seconds an agent gives a hook, and short of a prompt
/// waiting on an app that has stopped reading.
const REPORT_TIMEOUT: Duration = Duration::from_secs(2);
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
/// What a worker's own options say, each meaningless without `--subagent`.
const WORKER_DETAIL_OPTIONS: [&str; 4] = [
    "subagent-phase",
    "subagent-type",
    "subagent-wakes",
    "subagent-parent",
];

pub(crate) fn state_list() -> String {
    let words: Vec<&str> = ReportedState::ALL.iter().map(|it| it.word()).collect();
    words.join(", ")
}

pub(crate) fn run_state(arguments: &[String], environment: &Environment) -> Outcome {
    let state = arguments
        .first()
        .and_then(|word| ReportedState::from_word(word))
        .ok_or_else(|| UsageError::new(format!("state needs one of: {}", state_list())))?;
    let options = CommandOptions::parse(&arguments[1..], &STATE_OPTIONS, &[])?;
    let mut report = SessionStateReport::new(state);
    report.session = session_id(
        options
            .get("session")
            .or(environment.get(pane_variables::PANE_ID).map(String::as_str)),
    );
    report.working_directory = options
        .get("cwd")
        .map(str::to_owned)
        .or_else(|| worktree_path(environment))
        .or_else(current_directory);
    report.pid = Some(match options.int32("pid")? {
        Some(pid) => pid,
        None => reporting_pid(environment),
    });
    report.message = options.get("message").map(str::to_owned);
    report.agent_id = options.get("agent").map(str::to_owned);
    report.is_from_shell_integration = options.is_true("shell");
    report.worker = worker_report(&options)?;
    report.starts_turn = options.is_true("new-turn");
    report.resumes_after_workers = options.is_true("resumes");
    report.workers_out = options.get("out").map(|list| {
        list.split(',')
            .filter(|id| !id.is_empty())
            .map(|id| WorkerReport::new(id, WorkerPhase::Working))
            .collect()
    });
    send_report(&report, environment)
}

fn worker_report(options: &CommandOptions) -> Result<Option<WorkerReport>, UsageError> {
    let Some(id) = options.get("subagent") else {
        return match WORKER_DETAIL_OPTIONS
            .iter()
            .find(|name| options.get(name).is_some())
        {
            Some(orphan) => Err(UsageError::new(format!("--{orphan} needs --subagent"))),
            None => Ok(None),
        };
    };
    let phase = options
        .get("subagent-phase")
        .and_then(WorkerPhase::from_word)
        .ok_or_else(|| {
            let phases: Vec<&str> = WorkerPhase::ALL.iter().map(|it| it.word()).collect();
            let phases = phases.join(", ");
            UsageError::new(format!(
                "--subagent needs --subagent-phase, one of: {phases}"
            ))
        })?;
    let mut worker = WorkerReport::new(id, phase);
    worker.kind = options.get("subagent-type").map(str::to_owned);
    worker.wakes_agent = !options.is_false("subagent-wakes");
    worker.parent_id = options.get("subagent-parent").map(str::to_owned);
    Ok(Some(worker))
}

/// The program that ran this, the walk stopping short of the app itself: from a
/// prompt in one of its tabs, the shell or its `login`, which exits with it.
pub(crate) fn reporting_pid(environment: &Environment) -> i32 {
    let boundary = environment
        .get(pane_variables::APP_PID)
        .and_then(|pid| pid.parse().ok());
    let parent = i32::try_from(std::os::unix::process::parent_id()).unwrap_or(1);
    agent_hooks::reporting_pid(parent, boundary)
}

pub(crate) fn worktree_path(environment: &Environment) -> Option<String> {
    environment
        .get(WorktreePlaceholder::WorktreePath.variable())
        .cloned()
}

/// For a preexec hook. The pid is the shell's, so a shell that exits
/// mid-command clears its Working.
pub(crate) fn run_command_started(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["pid", "command"], &[])?;
    report_command_started(options.int32("pid")?, options.get("command"), environment);
    Ok(())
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
    let options = CommandOptions::parse(arguments, &["exit", "duration"], &[])?;
    let exit_code = options
        .int32("exit")?
        .ok_or_else(|| UsageError::new(format!("{COMMAND_FINISHED} needs --exit N")))?;
    report_command_finished(Some(exit_code), options.double("duration")?, environment);
    Ok(())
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
    report.session = calling_pane(environment);
    report.working_directory = worktree_path(environment);
    report.is_from_shell_integration = true;
    report
}

/// The pane the helper runs in, as the app named it in the pane's environment.
pub(crate) fn calling_pane(environment: &Environment) -> Option<Uuid> {
    session_id(environment.get(pane_variables::PANE_ID).map(String::as_str))
}

/// Not a UUID is no pane; the report still reaches the worktree by its directory.
fn session_id(text: Option<&str>) -> Option<Uuid> {
    text.and_then(wire_uuid::parse)
}

fn current_directory() -> Option<String> {
    std::env::current_dir()
        .ok()
        .map(|path| path.display().to_string())
}

/// To the pane's own app where the pane names one, else to this build's.
pub(crate) fn send_report(report: &SessionStateReport, environment: &Environment) -> Outcome {
    let unreached = |why: String| Failure::Said(format!("could not reach Multishell: {why}"));
    let socket = environment
        .get(pane_variables::SOCKET)
        .map(PathBuf::from)
        .or_else(|| StatePaths::for_this_build().map(|paths| paths.socket_file()))
        .ok_or_else(|| unreached("no home folder to find its socket in".to_owned()))?;
    let line = line_fitting_the_socket(report)
        .map_err(|error| unreached(format!("the report would not encode: {error}")))?;
    send(&line, &socket, Some(REPORT_TIMEOUT)).map_err(|error| unreached(error.to_string()))
}

/// Less the workers out where they would pass what the server reads: no list
/// prunes nothing, where a dropped line lost the whole report.
fn line_fitting_the_socket(report: &SessionStateReport) -> serde_json::Result<String> {
    let line = report.encoded_line()?;
    if line.len() <= MAX_LINE_LEN {
        return Ok(line);
    }
    let mut listless = report.clone();
    listless.workers_out = None;
    listless.encoded_line()
}
