//! The helper's requests to its own build's app, and what it says of an
//! answer that is a refusal or never comes.

mod refusal_wording;

use std::path::PathBuf;
use std::time::Duration;

use multishell_daemon::StatePaths;
use multishell_daemon::control::{ControlReply, ControlRequest};
use multishell_daemon::helper_socket::{MAX_LINE_LEN, SocketError, request};

use crate::Environment;
use crate::usage_error::Failure;
pub(crate) use refusal_wording::wording;

/// Names another socket, for the tests; a debug build's alone, so nothing
/// left in a release shell's environment turns its helper on another app.
pub(crate) const CONTROL_SOCKET_VARIABLE: &str = "MULTISHELL_CONTROL_SOCKET";
/// Long for a request the app answers on the spot.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
const SILENT: &str = "Multishell gave no answer; it may be older than this helper";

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

fn reply_within(
    request_to_send: &ControlRequest,
    environment: &Environment,
    timeout: Option<Duration>,
) -> Result<Result<Option<ControlReply>, SocketError>, Failure> {
    let line = request_to_send
        .encoded_line()
        .map_err(|error| Failure::Said(format!("the request would not encode: {error}")))?;
    if line.len() > MAX_LINE_LEN {
        return Err(Failure::Said(format!(
            "the request is too long: {} bytes, and Multishell reads {} KB at most; \
             send long text in parts",
            line.len(),
            MAX_LINE_LEN / 1024
        )));
    }
    let socket = control_socket(environment)?;
    Ok(request(&line, &socket, timeout).map(|answer| ControlReply::parse(&answer)))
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
    let answer = match reply_within(request_to_send, environment, timeout)? {
        Ok(answer) => answer,
        Err(SocketError::Failure(failure)) => {
            return Err(Failure::Said(format!(
                "could not reach Multishell, is it running? {failure}"
            )));
        }
        Err(no_answer @ SocketError::NoAnswer(_)) => {
            return Err(Failure::Said(no_answer.to_string()));
        }
    };
    let answer = answer.ok_or_else(|| Failure::Said(SILENT.to_owned()))?;
    if let Some(refusal) = &answer.refusal {
        return Err(refused(refusal));
    }
    Ok(answer.output)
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

fn print_answer(text: Option<String>) -> Result<i32, Failure> {
    if let Some(text) = text {
        println!("{text}");
    }
    Ok(0)
}

pub(crate) fn refused(refusal: &multishell_daemon::control::ControlRefusal) -> Failure {
    Failure::Said(wording(refusal))
}

pub(crate) fn silent() -> Failure {
    Failure::Said(SILENT.to_owned())
}
