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
    Refused(ControlRefusal),
}

/// Blocks for `patience` at most. A copy still starting has the socket before
/// its window, so one with no window is asked again until then.
pub fn bring_running_copy_forward(socket: &Path, patience: Duration) -> BroughtForward {
    let Ok(line) = ControlRequest::BringForward {}.encoded_line() else {
        return BroughtForward::NoAnswer;
    };
    let deadline = Instant::now() + patience;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let answer = match request(&line, socket, Some(remaining)) {
            Ok(answer) => ControlReply::parse(&answer),
            Err(SocketError::Failure(_)) => return BroughtForward::NotRunning,
            Err(SocketError::NoAnswer(_)) => None,
        };
        match answer.map(|reply| reply.refusal) {
            None => return BroughtForward::NoAnswer,
            Some(None) => return BroughtForward::Done,
            Some(Some(ControlRefusal::NoWindow {}))
                if deadline > Instant::now() + RETRY_INTERVAL =>
            {
                std::thread::sleep(RETRY_INTERVAL);
            }
            Some(Some(refusal)) => return BroughtForward::Refused(refusal),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    use multishell_test_support::scratch::ScratchSocket;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);

    /// Answers each request with the next of `replies`, the last again and again.
    fn app_answering(socket: &ScratchSocket, replies: Vec<String>) {
        let listener = UnixListener::bind(socket.path()).unwrap();
        std::thread::spawn(move || {
            for (index, mut connection) in listener.incoming().flatten().enumerate() {
                let mut request = String::new();
                let _ = connection.read_to_string(&mut request);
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
