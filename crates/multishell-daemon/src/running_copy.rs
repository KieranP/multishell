//! The copy of this build already running, asked over its helper socket to come
//! forward: by a second launch, and by `multishell open`.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::control::{ControlRefusal, ControlReply, ControlRequest};
use crate::helper_socket::{SocketError, request};

const RETRY_INTERVAL: Duration = Duration::from_millis(100);

/// What asking the running copy to come forward came to.
#[derive(Clone, Debug, PartialEq)]
pub enum BroughtForward {
    Done,
    NotRunning,
    /// It holds the socket and said nothing it was understood by.
    NoAnswer,
    /// Its socket could not be reached, so it may be running or not.
    OutOfReach(SocketError),
    Refused(ControlRefusal),
}

/// Blocks for `patience` at most. A copy still starting has the socket before
/// its window, so one with no window is asked again until then.
pub fn bring_running_copy_forward(socket: &Path, patience: Duration) -> BroughtForward {
    let Ok(line) = ControlRequest::BringForward {}.encoded_line() else {
        return BroughtForward::NoAnswer;
    };
    let deadline = Instant::now() + patience;
    let mut has_no_window = false;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let answer = match request(&line, socket, Some(remaining)) {
            Ok(answer) => ControlReply::parse(&answer),
            Err(SocketError::NoAnswer(_)) => None,
            Err(error) if error.is_nobody_listening() || error.is_hang_up() => {
                return BroughtForward::NotRunning;
            }
            Err(error) => return BroughtForward::OutOfReach(error),
        };
        match answer.map(|reply| reply.refusal) {
            None if has_no_window => {
                return BroughtForward::Refused(ControlRefusal::NoWindow {});
            }
            None => return BroughtForward::NoAnswer,
            Some(None) => return BroughtForward::Done,
            Some(Some(ControlRefusal::NoWindow {}))
                if deadline > Instant::now() + RETRY_INTERVAL =>
            {
                has_no_window = true;
                std::thread::sleep(RETRY_INTERVAL);
            }
            Some(Some(refusal)) => return BroughtForward::Refused(refusal),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixListener;

    use multishell_test_support::request_line::read_request_line;
    use multishell_test_support::scratch::ScratchSocket;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);

    /// Answers each request with the next of `replies`, the last again and again.
    fn app_answering(socket: &ScratchSocket, replies: Vec<String>) {
        let listener = UnixListener::bind(socket.path()).unwrap();
        std::thread::spawn(move || {
            for (index, mut connection) in listener.incoming().flatten().enumerate() {
                read_request_line(&mut connection);
                let reply = replies.get(index).or(replies.last());
                let _ = connection.write_all(reply.map_or(&[], |it| it.as_bytes()));
            }
        });
    }

    fn line(reply: &ControlReply) -> String {
        reply.encoded_line().unwrap()
    }

    #[test]
    fn a_copy_whose_window_is_still_opening_is_asked_until_it_comes_forward() {
        let socket = ScratchSocket::new("forward");
        let no_window = line(&ControlReply::refused(ControlRefusal::NoWindow {}));
        app_answering(
            &socket,
            vec![no_window.clone(), no_window, line(&ControlReply::done())],
        );
        let brought = bring_running_copy_forward(socket.path(), PATIENCE);
        assert_eq!(brought, BroughtForward::Done);
    }

    #[test]
    fn a_copy_that_never_opens_a_window_is_given_up_on() {
        let socket = ScratchSocket::new("forward");
        let refusal = ControlRefusal::NoWindow {};
        app_answering(&socket, vec![line(&ControlReply::refused(refusal.clone()))]);
        let brought = bring_running_copy_forward(socket.path(), Duration::from_millis(400));
        assert_eq!(brought, BroughtForward::Refused(refusal));
    }

    #[test]
    fn a_copy_with_no_window_that_then_stops_answering_is_still_said_to_have_none() {
        let socket = ScratchSocket::new("forward");
        let no_window = line(&ControlReply::refused(ControlRefusal::NoWindow {}));
        app_answering(&socket, vec![no_window, String::new()]);

        let brought = bring_running_copy_forward(socket.path(), PATIENCE);

        let refusal = ControlRefusal::NoWindow {};
        assert_eq!(brought, BroughtForward::Refused(refusal));
    }

    #[test]
    fn a_copy_whose_socket_may_not_be_reached_is_not_taken_for_none_running() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let socket = ScratchSocket::new("forward");
        let _listener = UnixListener::bind(socket.path()).unwrap();
        std::fs::set_permissions(socket.path(), Permissions::from_mode(0o000)).unwrap();

        let brought = bring_running_copy_forward(socket.path(), PATIENCE);

        assert!(
            matches!(brought, BroughtForward::OutOfReach(_)),
            "{brought:?}"
        );
    }

    #[test]
    fn an_older_copy_that_says_nothing_is_told_apart_from_none_running() {
        let older = ScratchSocket::new("forward");
        app_answering(&older, vec![String::new()]);
        let nobody = ScratchSocket::new("forward");
        assert_eq!(
            bring_running_copy_forward(older.path(), PATIENCE),
            BroughtForward::NoAnswer
        );
        assert_eq!(
            bring_running_copy_forward(nobody.path(), PATIENCE),
            BroughtForward::NotRunning
        );
    }
}
