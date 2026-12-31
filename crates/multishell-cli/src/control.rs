//! The helper's requests to its own build's app, and what it says of an
//! answer that is a refusal or never comes.

mod refusal_wording;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use multishell_daemon::control::{ControlRefusal, ControlReply, ControlRequest, DescribedPane};
use multishell_daemon::helper_socket::{MAX_LINE_LEN, SocketError, request};
use multishell_daemon::{StatePaths, helper_socket_beside};
use uuid::Uuid;

use crate::Environment;
use crate::outcome::{Failure, Outcome};
use crate::standard_output::print_line;
use refusal_wording::wording;

/// Names another socket, for the tests; a debug build's alone, so nothing
/// left in a release shell's environment turns its helper on another app.
pub(crate) const CONTROL_SOCKET_VARIABLE: &str = "MULTISHELL_CONTROL_SOCKET";
/// Long for a request the app answers on the spot.
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a request on a tab's rows is asked again while they are read.
const FILE_TAB_READ_TIMEOUT: Duration = Duration::from_secs(5);
const FILE_TAB_READ_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// This build's own daemon, never the pane's `MULTISHELL_SOCKET`: a debug helper
/// run in a release app's tab drives the debug app.
pub(crate) fn control_socket(environment: &Environment) -> Result<PathBuf, Failure> {
    if cfg!(debug_assertions)
        && let Some(path) = environment.get(CONTROL_SOCKET_VARIABLE)
    {
        return Ok(PathBuf::from(path));
    }
    own_socket()
        .ok_or_else(|| Failure::Said("no home folder to find Multishell's socket in".to_owned()))
}

/// A build copied to a host has its daemon's socket beside it, any other its app's.
pub(crate) fn own_socket() -> Option<PathBuf> {
    let helper = std::env::current_exe().ok();
    helper
        .and_then(|helper| helper_socket_beside(&helper))
        .or_else(|| Some(StatePaths::for_this_build()?.socket_file()))
}

/// What came back of a request the app was sent.
pub(crate) enum AppAnswer {
    Replied(ControlReply),
    /// As an older app does, and as one quitting may.
    ClosedSilently,
    /// Not reached, hung up on, or out of time.
    Failed(SocketError),
}

impl AppAnswer {
    /// A refusal included; no reply at all fails in words.
    fn into_reply(self) -> Result<ControlReply, Failure> {
        match self {
            AppAnswer::Replied(reply) => Ok(reply),
            AppAnswer::ClosedSilently => Err(no_answer_failure()),
            AppAnswer::Failed(SocketError::Failure(failure)) => Err(Failure::Said(format!(
                "could not reach Multishell, is it running? `multishell open` starts it. {failure}"
            ))),
            AppAnswer::Failed(no_answer @ SocketError::NoAnswer(_)) => {
                Err(Failure::Said(no_answer.to_string()))
            }
        }
    }
}

/// `timeout` `None` waits as long as the app takes. Fails where the request was
/// never sent.
pub(crate) fn ask_app(
    request_to_send: &ControlRequest,
    environment: &Environment,
    timeout: Option<Duration>,
) -> Result<AppAnswer, Failure> {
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
    Ok(match request(&line, &socket, timeout) {
        Ok(text) => {
            ControlReply::parse(&text).map_or(AppAnswer::ClosedSilently, AppAnswer::Replied)
        }
        Err(error) => AppAnswer::Failed(error),
    })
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
    output_of(reply(request_to_send, environment)?)
}

pub(crate) fn output_of(reply: ControlReply) -> Result<Option<String>, Failure> {
    match &reply.refusal {
        Some(refusal) => Err(refused(refusal)),
        None => Ok(reply.output),
    }
}

/// As `output`, with `None` where `remaining` ran out first, so a wait ends
/// saying how long it waited and not that one look went unanswered.
pub(crate) fn output_unless_cut_short(
    request_to_send: &ControlRequest,
    environment: &Environment,
    remaining: Duration,
) -> Result<Option<String>, Failure> {
    match ask_app(request_to_send, environment, Some(remaining))? {
        AppAnswer::Failed(SocketError::NoAnswer(_)) => Ok(None),
        answer => Ok(Some(output_of(answer.into_reply()?)?.unwrap_or_default())),
    }
}

/// As `output`, with a refusal left for the caller to read.
pub(crate) fn reply(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Result<ControlReply, Failure> {
    ask_app(request_to_send, environment, Some(ANSWER_TIMEOUT))?.into_reply()
}

/// The pane an app's output describes; any other output is no answer, as acting on
/// a guess at it could reach the wrong worktree.
pub(crate) fn described_pane(output: Option<&str>) -> Result<DescribedPane, Failure> {
    output
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or_else(no_answer_failure)
}

/// Prints what the app answered.
pub(crate) fn ask(request_to_send: &ControlRequest, environment: &Environment) -> Outcome {
    print_output(output(request_to_send, environment)?)
}

/// As `ask`, waiting as long as the app takes, for a request it answers
/// once git has.
pub(crate) fn ask_without_timeout(
    request_to_send: &ControlRequest,
    environment: &Environment,
) -> Outcome {
    let reply = ask_app(request_to_send, environment, None)?.into_reply()?;
    print_output(output_of(reply)?)
}

/// As `ask`, asked again while `tab`'s rows are read, each ask its own timeout; a wait that runs
/// out ends on that refusal. `None` waits on any tab.
pub(crate) fn ask_once_read(
    request_to_send: &ControlRequest,
    tab: Option<Uuid>,
    environment: &Environment,
) -> Outcome {
    let deadline = Instant::now() + FILE_TAB_READ_TIMEOUT;
    loop {
        let reply = reply(request_to_send, environment)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        match &reply.refusal {
            None => return print_output(reply.output),
            Some(ControlRefusal::FileTabNotRead { id })
                if tab.is_none_or(|tab| *id == tab) && !remaining.is_zero() =>
            {
                std::thread::sleep(FILE_TAB_READ_POLL_INTERVAL.min(remaining));
            }
            Some(refusal) => return Err(refused(refusal)),
        }
    }
}

fn print_output(output: Option<String>) -> Outcome {
    match output {
        Some(text) => print_line(&text),
        None => Ok(()),
    }
}

pub(crate) fn refused(refusal: &ControlRefusal) -> Failure {
    Failure::Said(wording(refusal))
}

pub(crate) fn no_answer_failure() -> Failure {
    Failure::Said("Multishell gave no answer; it may be older than this helper".to_owned())
}
