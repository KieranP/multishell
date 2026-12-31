use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec};
use tokio::io::Interest;
use tokio::net::UnixStream;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use super::address::{send_without_signal, suppress_sigpipe};
use super::descriptor::set_nonblocking;

/// How long a client that stopped reading may hold the write up. A slow one
/// still reading may take longer: a screenshot's line runs to megabytes.
const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(5);

/// No event says a client closed after its half-close, so the reply asks.
const HANG_UP_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// The connection a line arrived on, lent while the handler runs: the server
/// closes it at the client's EOF, often straight after.
pub(crate) struct SocketReplyChannel<'connection> {
    pub(super) connection: BorrowedFd<'connection>,
    pub(super) lane: &'connection Arc<ReplyLane>,
}

impl SocketReplyChannel<'_> {
    /// A reply that outlives the connection, or `None` where no descriptor is
    /// free. A duplicate, so the server closing its own leaves this one open.
    pub(crate) fn open(&self) -> Option<SocketReply> {
        let copy = self.connection.try_clone_to_owned().ok()?;
        Some(SocketReply::new(copy, Arc::clone(self.lane)))
    }
}

/// One answer down a connection, written off the caller's thread and then
/// closed. Dropped unsent it closes too, which the client reads as no answer.
pub(crate) struct SocketReply {
    connection: Option<Arc<OwnedFd>>,
    lane: Arc<ReplyLane>,
    stall_timeout: Duration,
    hang_up_watch: Option<(AbortHandle, Arc<AtomicBool>)>,
}

impl SocketReply {
    pub(crate) fn new(connection: OwnedFd, lane: Arc<ReplyLane>) -> Self {
        suppress_sigpipe(connection.as_fd());
        Self {
            connection: Some(Arc::new(connection)),
            lane,
            stall_timeout: DEFAULT_STALL_TIMEOUT,
            hang_up_watch: None,
        }
    }

    #[cfg(test)]
    fn with_stall_timeout(mut self, stall_timeout: Duration) -> Self {
        self.stall_timeout = stall_timeout;
        self
    }

    /// `on_hang_up` once, should the client close before the answer is sent:
    /// a helper killed mid-request. Its half-close after the request is not one.
    pub(crate) fn watch_for_hang_up(&mut self, on_hang_up: impl FnOnce() + Send + 'static) {
        self.stop_watching_for_hang_up();
        let Some(connection) = &self.connection else {
            return;
        };
        let connection = Arc::downgrade(connection);
        let answered = Arc::new(AtomicBool::new(false));
        let watch = self.lane.runtime.spawn(watch_for_hang_up(
            connection,
            Arc::clone(&answered),
            on_hang_up,
        ));
        self.hang_up_watch = Some((watch.abort_handle(), answered));
    }

    pub(crate) fn send(mut self, text: impl Into<String>) {
        self.stop_watching_for_hang_up();
        if let Some(connection) = self.connection.take() {
            self.lane.write(Outgoing {
                connection,
                bytes: text.into().into_bytes(),
                stall_timeout: self.stall_timeout,
            });
        }
    }

    fn stop_watching_for_hang_up(&mut self) {
        if let Some((watch, answered)) = self.hang_up_watch.take() {
            answered.store(true, Ordering::SeqCst);
            watch.abort();
        }
    }
}

impl Drop for SocketReply {
    fn drop(&mut self) {
        self.stop_watching_for_hang_up();
    }
}

async fn watch_for_hang_up(
    connection: Weak<OwnedFd>,
    answered: Arc<AtomicBool>,
    on_hang_up: impl FnOnce(),
) {
    let mut ticks = tokio::time::interval(HANG_UP_POLL_INTERVAL);
    ticks.tick().await;
    loop {
        ticks.tick().await;
        let Some(connection) = connection.upgrade() else {
            return;
        };
        if client_has_hung_up(connection.as_fd()) && !answered.load(Ordering::SeqCst) {
            on_hang_up();
            return;
        }
    }
}

/// POLLHUP comes only once both halves are shut, on macOS and Linux alike.
fn client_has_hung_up(connection: BorrowedFd<'_>) -> bool {
    let mut pollers = [PollFd::from_borrowed_fd(connection, PollFlags::OUT)];
    let ready = rustix::event::poll(&mut pollers, Some(&Timespec::default()));
    ready.is_ok_and(|count| count > 0) && pollers[0].revents().contains(PollFlags::HUP)
}

struct Outgoing {
    connection: Arc<OwnedFd>,
    bytes: Vec<u8>,
    stall_timeout: Duration,
}

/// One connection's replies in turn, as two at once interleave. Lanes run side
/// by side, so a client that stopped reading holds up only its own.
pub(crate) struct ReplyLane {
    runtime: Handle,
    writer: OnceLock<mpsc::UnboundedSender<Outgoing>>,
}

impl ReplyLane {
    /// The writer starts with the first reply: a report's connection never answers.
    pub(crate) fn new(runtime: Handle) -> Self {
        Self {
            runtime,
            writer: OnceLock::new(),
        }
    }

    fn write(&self, outgoing: Outgoing) {
        let writer = self.writer.get_or_init(|| {
            let (sender, receiver) = mpsc::unbounded_channel();
            self.runtime.spawn(write_in_turn(receiver));
            sender
        });
        let _runtime_ended = writer.send(outgoing);
    }
}

async fn write_in_turn(mut replies: mpsc::UnboundedReceiver<Outgoing>) {
    while let Some(reply) = replies.recv().await {
        let _hung_up = write_all(reply).await;
    }
}

/// Every byte, a full buffer waited out for at most the stall timeout, which
/// starts again on any progress: it bounds a stall, not the whole answer.
async fn write_all(reply: Outgoing) -> io::Result<()> {
    // A copy of its own, as the hang-up watch holds the reply's while it writes.
    let copy = reply.connection.try_clone()?;
    set_nonblocking(copy.as_fd());
    let connection = UnixStream::from_std(std::os::unix::net::UnixStream::from(copy))?;
    let mut unsent = reply.bytes.as_slice();
    while !unsent.is_empty() {
        let sent = tokio::time::timeout(reply.stall_timeout, async {
            loop {
                connection.writable().await?;
                match connection.try_io(Interest::WRITABLE, || {
                    send_without_signal(connection.as_fd(), unsent)
                }) {
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
                    result => return result,
                }
            }
        })
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        unsent = unsent.get(sent..).unwrap_or_default();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc as std_mpsc;
    use std::time::Instant;

    use super::*;

    fn reply_on(socket: UnixStream) -> SocketReply {
        SocketReply::new(
            OwnedFd::from(socket),
            Arc::new(ReplyLane::new(Handle::current())),
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_read_slower_than_the_timeout_but_never_stalled_arrives_whole() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(&ours, 4096).unwrap();
        let long = "x".repeat(48 * 1024);
        let stall_timeout = Duration::from_millis(400);
        let started = Instant::now();

        reply_on(ours)
            .with_stall_timeout(stall_timeout)
            .send(long.clone());
        let received = tokio::task::spawn_blocking(move || {
            let mut received = 0;
            let mut chunk = [0u8; 4096];
            while let Ok(count) = theirs.read(&mut chunk) {
                if count == 0 {
                    break;
                }
                received += count;
                std::thread::sleep(Duration::from_millis(50));
            }
            received
        })
        .await
        .unwrap();

        assert!(
            started.elapsed() > stall_timeout,
            "read for longer than the timeout"
        );
        assert_eq!(received, long.len());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_watched_reply_says_its_client_hung_up_but_not_that_it_finished_writing() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut reply = reply_on(ours);
        let (hung_up, hang_up) = std_mpsc::channel();
        reply.watch_for_hang_up(move || {
            let _ = hung_up.send(());
        });

        theirs.shutdown(std::net::Shutdown::Write).unwrap();
        let early = tokio::task::spawn_blocking(move || {
            let early = hang_up.recv_timeout(Duration::from_millis(600)).is_ok();
            (early, hang_up)
        });
        let (early, hang_up) = early.await.unwrap();
        assert!(!early);
        drop(theirs);

        let later =
            tokio::task::spawn_blocking(move || hang_up.recv_timeout(Duration::from_secs(5)));
        assert!(later.await.unwrap().is_ok());
        drop(reply);
    }
}
