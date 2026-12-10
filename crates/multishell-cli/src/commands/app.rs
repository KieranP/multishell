//! `info` and `quit`: the app as a whole.

use std::time::{Duration, Instant};

use multishell_daemon::control::ControlRequest;
use multishell_daemon::helper_socket::{SocketError, send};

use super::{INFO, QUIT};
use crate::Environment;
use crate::arguments::is_forced;
use crate::control::{ask, control_socket, refused, reply, silent};
use crate::usage_error::{Failure, Outcome, UsageError};

/// How long `quit` waits for the app to go.
const QUIT_WAIT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(200);

pub(super) fn run_info(arguments: &[String], environment: &Environment) -> Outcome {
    if !arguments.is_empty() {
        return Err(UsageError::new("info takes no arguments", INFO).into());
    }
    ask(&ControlRequest::Info {}, environment)
}

pub(super) fn run_quit(arguments: &[String], environment: &Environment) -> Outcome {
    let force = is_forced(arguments, QUIT)?;
    quit(force, environment, QUIT_WAIT)
}

/// Returns once the socket is gone, the answer itself racing the exit. An app
/// that is not there has nothing to quit.
fn quit(force: bool, environment: &Environment, wait: Duration) -> Outcome {
    let answer = match reply(&ControlRequest::Quit { force }, environment)? {
        Ok(answer) => answer,
        Err(SocketError::Failure(_)) => return Ok(0),
        Err(no_answer) => return Err(Failure::Said(no_answer.to_string())),
    };
    if let Some(refusal) = answer.as_ref().and_then(|it| it.refusal.as_ref()) {
        return Err(refused(refusal));
    }
    let socket = control_socket(environment)?;
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if send("", &socket, None).is_err() {
            return Ok(0);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    // No answer is a quit racing its reply, unless the app stays up.
    if answer.is_none() {
        return Err(silent());
    }
    Err(Failure::Said("Multishell is still running".to_owned()))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    use multishell_test_support::scratch::ScratchSocket;

    use super::*;
    use crate::control::CONTROL_SOCKET_VARIABLE;

    /// Reads each request and closes without a word, as an older app does.
    fn app_answering_nothing(socket: &ScratchSocket) {
        let listener = UnixListener::bind(socket.path()).unwrap();
        std::thread::spawn(move || {
            for mut connection in listener.incoming().flatten() {
                let mut request = String::new();
                let _ = connection.read_to_string(&mut request);
                let _ = connection.flush();
            }
        });
    }

    #[test]
    fn quitting_an_app_that_answers_nothing_and_stays_up_says_it_may_be_older() {
        let socket = ScratchSocket::new("quit-silent");
        app_answering_nothing(&socket);
        let environment = Environment::from([(
            CONTROL_SOCKET_VARIABLE.to_owned(),
            socket.path().display().to_string(),
        )]);

        let failure = quit(false, &environment, Duration::from_millis(400)).unwrap_err();

        let Failure::Said(text) = failure else {
            panic!("{failure:?}");
        };
        assert!(text.contains("older than this helper"), "{text}");
    }
}
