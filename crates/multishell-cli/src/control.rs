//! The helper's requests to its own build's app, and what it says of an
//! answer that is a refusal or never comes.

mod refusal_wording;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use multishell_daemon::StatePaths;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest};
use multishell_daemon::helper_socket::{MAX_LINE_LEN, SocketError, request};
use uuid::Uuid;

use crate::Environment;
use crate::standard_output::print_line;
use crate::usage_error::Failure;
pub(crate) use refusal_wording::wording;

/// Names another socket, for the tests; a debug build's alone, so nothing
/// left in a release shell's environment turns its helper on another app.
pub(crate) const CONTROL_SOCKET_VARIABLE: &str = "MULTISHELL_CONTROL_SOCKET";
/// Long for a request the app answers on the spot.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
const SILENT: &str = "Multishell gave no answer; it may be older than this helper";
/// How long a request on a tab's rows is asked again while they are read.
const FILE_TAB_READ_TIMEOUT: Duration = Duration::from_secs(5);
const FILE_TAB_READ_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// This build's own app, never the pane's `MULTISHELL_SOCKET`: a debug helper
/// run in a release app's tab drives the debug app.
pub(crate) fn control_socket(environment: &Environment) -> Result<PathBuf, Failure> {
    if cfg!(debug_assertions)
        && let Some(path) = environment.get(CONTROL_SOCKET_VARIABLE)
    {
        return Ok(PathBuf::from(path));
    }
    StatePaths::for_this_build()
        .map(|paths| paths.socket_file())
        .ok_or_else(|| Failure::Said("no home folder to find Multishell's socket in".to_owned()))
}

/// The app's answer, `None` where it closed without one, as an older app
/// does and as one quitting may.
pub(crate) fn reply(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<Result<Option<ControlReply>, SocketError>, Failure> {
    reply_within(request_to_send, environment, Some(ANSWER_TIMEOUT))
}

pub(crate) fn reply_within(
    request_to_send: &ControlRequest,
    environment: &Environment,
    timeout: Option<Duration>,
) -> Result<Result<Option<ControlReply>, SocketError>, Failure> {
    let line = request_to_send
        .encoded_line()
        .map_err(|error| Failure::Said(format!("the request would not encode: {error}")))?;
    if line.len() > MAX_LINE_LEN {
        return Err(Failure::Said(format!(
            "the request is too long: {} bytes, and Multishell reads {} KB at most; {}",
            line.len(),
            MAX_LINE_LEN / 1024,
            how_to_send_less(request_to_send)
        )));
    }
    let socket = control_socket(environment)?;
    Ok(request(&line, &socket, timeout).map(|answer| ControlReply::parse(&answer)))
}

fn how_to_send_less(request: &ControlRequest) -> &'static str {
    match request {
        ControlRequest::StandInServices { .. } => {
            "a stand-in goes whole, so give it fewer pull requests and runs"
        }
        _ => "send long text in parts",
    }
}

/// What the app answered: its output, `None` for a plain done. A refusal, or
/// no answer at all, fails in words.
pub(crate) fn output(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<Option<String>, Failure> {
    output_within(request_to_send, environment, Some(ANSWER_TIMEOUT))
}

fn output_within(
    request_to_send: &ControlRequest,
    environment: &Environment,
    timeout: Option<Duration>,
) -> Result<Option<String>, Failure> {
    output_of(answer_within(request_to_send, environment, timeout)?)
}

fn output_of(answer: ControlReply) -> Result<Option<String>, Failure> {
    if let Some(refusal) = &answer.refusal {
        return Err(refused(refusal));
    }
    Ok(answer.output)
}

/// As `output`, with `None` where `remaining` ran out first, so a wait ends
/// saying how long it waited and not that one look went unanswered.
pub(crate) fn output_unless_cut_short(
    request_to_send: &ControlRequest,
    environment: &Environment,
    remaining: Duration,
) -> Result<Option<String>, Failure> {
    match reply_within(request_to_send, environment, Some(remaining))? {
        Err(SocketError::NoAnswer(_)) => Ok(None),
        answer => Ok(Some(output_of(answered(answer)?)?.unwrap_or_default())),
    }
}

/// As `output`, with a refusal answered for the caller to read.
pub(crate) fn answer(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<ControlReply, Failure> {
    answer_within(request_to_send, environment, Some(ANSWER_TIMEOUT))
}

/// The app's reply, a refusal included; no answer at all fails in words.
fn answer_within(
    request_to_send: &ControlRequest,
    environment: &Environment,
    timeout: Option<Duration>,
) -> Result<ControlReply, Failure> {
    answered(reply_within(request_to_send, environment, timeout)?)
}

fn answered(answer: Result<Option<ControlReply>, SocketError>) -> Result<ControlReply, Failure> {
    let answer = match answer {
        Ok(answer) => answer,
        Err(SocketError::Failure(failure)) => {
            return Err(Failure::Said(format!(
                "could not reach Multishell, is it running? `multishell open` starts it. {failure}"
            )));
        }
        Err(no_answer @ SocketError::NoAnswer(_)) => {
            return Err(Failure::Said(no_answer.to_string()));
        }
    };
    answer.ok_or_else(|| Failure::Said(SILENT.to_owned()))
}

/// Prints what the app answered.
pub(crate) fn ask(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<i32, Failure> {
    print_answer(output(request_to_send, environment)?)
}

/// As `ask`, waiting as long as the app takes, for a request it answers
/// once git has.
pub(crate) fn ask_without_timeout(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<i32, Failure> {
    print_answer(output_within(request_to_send, environment, None)?)
}

/// As `ask`, asked again while `tab`'s rows are read, each ask its own
/// timeout; a wait that runs out ends on that refusal. `None` waits on any tab,
/// for a request naming a file.
pub(crate) fn ask_once_read(
    request_to_send: &ControlRequest,
    tab: Option<Uuid>,
    environment: &Environment,
) -> Result<i32, Failure> {
    let deadline = Instant::now() + FILE_TAB_READ_TIMEOUT;
    loop {
        let answer = answer(request_to_send, environment)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        match &answer.refusal {
            None => return print_answer(answer.output),
            Some(ControlRefusal::FileTabNotRead { id })
                if tab.is_none_or(|tab| *id == tab) && !remaining.is_zero() =>
            {
                std::thread::sleep(FILE_TAB_READ_POLL_INTERVAL.min(remaining));
            }
            Some(refusal) => return Err(refused(refusal)),
        }
    }
}

fn print_answer(text: Option<String>) -> Result<i32, Failure> {
    if let Some(text) = text {
        print_line(&text)?;
    }
    Ok(0)
}

pub(crate) fn refused(refusal: &multishell_daemon::control::ControlRefusal) -> Failure {
    Failure::Said(wording(refusal))
}

pub(crate) fn silent() -> Failure {
    Failure::Said(SILENT.to_owned())
}
