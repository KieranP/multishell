//! Connects, writes, and for a request reads the one-line answer. Blocking: for
//! the command-line helper, and the app before it has a window to hold up.

use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use rustix::event::PollFlags;
use rustix::net::Shutdown;

use super::address::{connect, new_socket, send_without_signal};
use super::deadline::Deadline;
use super::descriptor::set_nonblocking;
use super::error::{SocketError, SocketFailure, SocketFailureKind, SocketNoAnswer};

const READ_CHUNK: usize = 4096;
const CONNECT_RETRY_INTERVAL: Duration = Duration::from_millis(10);

/// Writes `text`. `timeout` `None` waits as long as the listener takes to read it.
pub fn send(text: &str, socket: &Path, timeout: Option<Duration>) -> Result<(), SocketError> {
    let (connection, deadline) = connected(socket, timeout)?;
    write(text.as_bytes(), connection.as_fd(), socket, deadline)
}

/// Writes `text`, closes the writing half, and reads a line: empty where the
/// listener closed without an answer. `timeout` `None` waits as long as it takes.
pub fn request(
    text: &str,
    socket: &Path,
    timeout: Option<Duration>,
) -> Result<String, SocketError> {
    let (connection, deadline) = connected(socket, timeout)?;
    write(text.as_bytes(), connection.as_fd(), socket, deadline)?;
    let _not_connected = rustix::net::shutdown(&connection, Shutdown::Write);

    let mut answer = Vec::new();
    let mut chunk = [0u8; READ_CHUNK];
    loop {
        let error = match rustix::io::read(&connection, &mut chunk) {
            Ok(count) => {
                answer.extend_from_slice(chunk.get(..count).unwrap_or_default());
                // A program the app forked as it accepted holds the connection open past its close.
                if count == 0 || answer.ends_with(b"\n") {
                    return Ok(String::from_utf8_lossy(&answer).into_owned());
                }
                continue;
            }
            Err(errno) => io::Error::from(errno),
        };
        match (error.kind(), deadline) {
            (io::ErrorKind::Interrupted, _) => {}
            (io::ErrorKind::WouldBlock, Some(deadline)) => {
                wait(PollFlags::IN, connection.as_fd(), deadline, socket)?
            }
            _ => return Err(SocketFailure::from_io("read", &error, socket).into()),
        }
    }
}

/// A blocking stream to what listens at `socket`, whose path may be longer than std would take.
pub(crate) fn connected_stream(socket: &Path) -> Result<UnixStream, SocketFailure> {
    let connection = new_socket(socket)?;
    connect(connection.as_fd(), socket)?;
    Ok(UnixStream::from(connection))
}

/// Non-blocking under a deadline, so each wait is the deadline's `poll`.
fn set_deadline_on(timeout: Option<Duration>, connection: BorrowedFd<'_>) -> Option<Deadline> {
    let timeout = timeout?;
    set_nonblocking(connection);
    Some(Deadline::after(timeout))
}

fn wait(
    events: PollFlags,
    connection: BorrowedFd<'_>,
    deadline: Deadline,
    socket: &Path,
) -> Result<(), SocketNoAnswer> {
    if deadline.wait_until_ready(connection, events) {
        return Ok(());
    }
    Err(SocketNoAnswer {
        path: socket.to_path_buf(),
        timeout: deadline.timeout,
    })
}

/// Linux turns a non-blocking connect to a full listen queue away with EAGAIN
/// where macOS refuses it, so the deadline covers the retries.
fn connected(
    socket: &Path,
    timeout: Option<Duration>,
) -> Result<(OwnedFd, Option<Deadline>), SocketError> {
    let connection = new_socket(socket)?;
    let deadline = set_deadline_on(timeout, connection.as_fd());
    loop {
        let failure = match connect(connection.as_fd(), socket) {
            Ok(()) => return Ok((connection, deadline)),
            Err(failure) => failure,
        };
        let is_queue_full = matches!(
            failure.kind,
            SocketFailureKind::System {
                errno: libc::EAGAIN,
                ..
            }
        );
        match deadline {
            Some(deadline) if is_queue_full && !deadline.is_past() => {
                std::thread::sleep(CONNECT_RETRY_INTERVAL);
            }
            Some(deadline) if is_queue_full => {
                return Err(SocketNoAnswer {
                    path: socket.to_path_buf(),
                    timeout: deadline.timeout,
                }
                .into());
            }
            _ => return Err(failure.into()),
        }
    }
}

/// Every byte, a full buffer waited out in the deadline's `poll` or, with
/// none, in a blocking send.
fn write(
    bytes: &[u8],
    connection: BorrowedFd<'_>,
    socket: &Path,
    deadline: Option<Deadline>,
) -> Result<(), SocketError> {
    let mut unsent = bytes;
    while !unsent.is_empty() {
        match send_without_signal(connection, unsent) {
            Ok(count) => unsent = unsent.get(count..).unwrap_or_default(),
            Err(error) => match (error.kind(), deadline) {
                (io::ErrorKind::Interrupted, _) => {}
                (io::ErrorKind::WouldBlock, Some(deadline)) => {
                    wait(PollFlags::OUT, connection, deadline, socket)?
                }
                _ => return Err(SocketFailure::from_io("write", &error, socket).into()),
            },
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use std::os::unix::net::UnixListener;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use multishell_test_support::scratch::ScratchSocket;

    use super::*;
    use crate::helper_socket::SocketFailureKind;

    /// Bound and listening with a backlog of one, nothing accepting until the
    /// test does.
    fn listening(socket: &ScratchSocket) -> UnixListener {
        let listener = new_socket(socket.path()).unwrap();
        crate::helper_socket::address::bind(listener.as_fd(), socket.path()).unwrap();
        rustix::net::listen(&listener, 1).unwrap();
        UnixListener::from(listener)
    }

    /// `call` on a thread of its own: `true` where it ran out of time within `within`.
    fn runs_out_of_time(
        within: Duration,
        call: impl FnOnce() -> Result<(), SocketError> + Send + 'static,
    ) -> bool {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(matches!(call(), Err(SocketError::NoAnswer(_))));
        });
        receiver.recv_timeout(within).unwrap_or(false)
    }

    /// Linux buffers about 200 KB on an unread Unix socket, macOS 8 KB.
    pub(crate) const LARGER_THAN_ANY_SOCKET_BUFFER: usize = 4_000_000;

    fn bytes_until_the_end(mut connection: impl io::Read) -> usize {
        let mut bytes = Vec::new();
        let _ = connection.read_to_end(&mut bytes);
        bytes.len()
    }

    #[test]
    fn a_report_to_a_listener_whose_queue_is_full_gives_up_within_its_timeout() {
        let socket = ScratchSocket::new("srv");
        let _listener = listening(&socket);
        for _ in 0..3 {
            let path = socket.path().to_path_buf();
            thread::spawn(move || UnixStream::connect(path));
        }
        thread::sleep(Duration::from_millis(200));
        let path = socket.path().to_path_buf();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let outcome = send("state\n", &path, Some(Duration::from_millis(300)));
            let _ = sender.send(outcome.is_err());
        });
        assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(true));
    }

    #[test]
    fn a_client_with_nobody_listening_gets_an_error_not_a_hang() {
        let socket = ScratchSocket::new("srv");
        let failure = send("hello\n", socket.path(), None).unwrap_err();
        let SocketError::Failure(failure) = failure else {
            panic!("wrong error: {failure:?}");
        };
        assert!(matches!(
            failure.kind,
            SocketFailureKind::System {
                operation: "connect",
                ..
            }
        ));
    }

    #[test]
    fn a_request_to_a_listener_that_never_reads_runs_out_of_time_while_sending() {
        let socket = ScratchSocket::new("srv");
        let listener = listening(&socket);
        let request_text = format!("{}\n", "a".repeat(LARGER_THAN_ANY_SOCKET_BUFFER));
        let length = request_text.len();
        let path = socket.path().to_path_buf();

        assert!(runs_out_of_time(Duration::from_secs(5), move || {
            request(&request_text, &path, Some(Duration::from_millis(300))).map(drop)
        }));
        let (connection, _) = listener.accept().unwrap();
        assert!(
            bytes_until_the_end(connection) < length,
            "it gave up mid-send"
        );
    }

    #[test]
    fn a_listener_that_hangs_up_mid_write_is_an_error_not_the_process_killed() {
        let socket = ScratchSocket::new("srv");
        let listener = listening(&socket);
        thread::spawn(move || drop(listener.accept()));

        let report = "a".repeat(LARGER_THAN_ANY_SOCKET_BUFFER);
        let outcome = send(&report, socket.path(), None);

        assert!(
            matches!(outcome, Err(SocketError::Failure(_))),
            "{outcome:?}"
        );
    }

    #[test]
    fn an_answer_is_over_at_its_newline_though_the_listener_holds_the_connection_open() {
        let socket = ScratchSocket::new("srv");
        let listener = listening(&socket);
        let (sender, held) = mpsc::channel();
        thread::spawn(move || {
            use std::io::Write;
            let (mut connection, _) = listener.accept().unwrap();
            connection.write_all(b"ans").unwrap();
            thread::sleep(Duration::from_millis(50));
            connection.write_all(b"wer\n").unwrap();
            sender.send(connection).unwrap();
        });

        let answer = request("ask\n", socket.path(), Some(Duration::from_secs(2)));

        assert_eq!(answer, Ok("answer\n".to_owned()));
        assert!(held.recv().is_ok());
    }

    #[test]
    fn an_answer_that_trickles_in_past_the_timeout_runs_out_of_time() {
        let socket = ScratchSocket::new("srv");
        let listener = listening(&socket);
        thread::spawn(move || {
            use std::io::{Read, Write};
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let mut byte = [0u8];
            while connection.read(&mut byte).unwrap_or(0) > 0 && byte[0] != b'\n' {}
            for _ in 0..20 {
                if connection.write_all(b"a").is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        let path = socket.path().to_path_buf();

        assert!(runs_out_of_time(Duration::from_secs(10), move || {
            request("ask\n", &path, Some(Duration::from_millis(400))).map(drop)
        }));
    }

    #[test]
    fn a_request_the_listener_reads_in_trickles_runs_out_of_time_while_sending() {
        let socket = ScratchSocket::new("srv");
        let listener = listening(&socket);
        let (total_sender, total_receiver) = mpsc::channel();
        thread::spawn(move || {
            use std::io::Read;
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let mut chunk = [0u8; 4096];
            let mut total = 0;
            for _ in 0..100 {
                match connection.read(&mut chunk) {
                    Ok(count) if count > 0 => total += count,
                    _ => break,
                }
                thread::sleep(Duration::from_millis(100));
            }
            let _ = total_sender.send(total);
        });
        let request_text = format!("{}\n", "a".repeat(LARGER_THAN_ANY_SOCKET_BUFFER));
        let length = request_text.len();
        let path = socket.path().to_path_buf();

        assert!(runs_out_of_time(Duration::from_secs(10), move || {
            request(&request_text, &path, Some(Duration::from_millis(400))).map(drop)
        }));
        let total = total_receiver
            .recv_timeout(Duration::from_secs(15))
            .unwrap();
        assert!(total < length, "it gave up mid-send");
    }

    #[test]
    fn a_send_to_a_listener_that_never_reads_runs_out_of_time() {
        let socket = ScratchSocket::new("srv");
        let _listener = listening(&socket);
        let report = format!("{}\n", "a".repeat(LARGER_THAN_ANY_SOCKET_BUFFER));
        let path = socket.path().to_path_buf();

        assert!(runs_out_of_time(Duration::from_secs(5), move || {
            send(&report, &path, Some(Duration::from_millis(300)))
        }));
    }
}
