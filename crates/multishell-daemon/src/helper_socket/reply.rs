use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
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
    pub(crate) connection: BorrowedFd<'connection>,
    pub(crate) lane: &'connection Arc<ReplyLane>,
}

impl SocketReplyChannel<'_> {
    /// A reply that outlives the connection, or `None` where no descriptor is
    /// free. A duplicate, so the server closing its own leaves this one open.
    pub(crate) fn open(&self) -> Option<SocketReply> {
        // SAFETY: F_DUPFD_CLOEXEC on a descriptor the borrow keeps open.
        let copy = unsafe { libc::fcntl(self.connection.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if copy < 0 {
            return None;
        }
        // SAFETY: fcntl returned a fresh descriptor nothing else owns.
        let copy = unsafe { OwnedFd::from_raw_fd(copy) };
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
    pub(crate) fn with_stall_timeout(mut self, stall_timeout: Duration) -> Self {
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
    let mut poller = libc::pollfd {
        fd: connection.as_raw_fd(),
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: poll reads and writes one live pollfd.
    let ready = unsafe { libc::poll(&raw mut poller, 1, 0) };
    ready > 0 && poller.revents & libc::POLLHUP != 0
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
        let _ = writer.send(outgoing);
    }
}

async fn write_in_turn(mut replies: mpsc::UnboundedReceiver<Outgoing>) {
    while let Some(reply) = replies.recv().await {
        let _ = write_all(reply).await;
    }
}

/// Every byte, a full buffer waited out for at most the stall timeout, which
/// starts again on any progress: it bounds a stall, not the whole answer.
async fn write_all(reply: Outgoing) -> io::Result<()> {
    set_nonblocking(reply.connection.as_fd());
    // SAFETY: the AsyncFd holds a strong reference, so the descriptor stays open while registered.
    let connection =
        unsafe { AsyncFd::register_with_interest(reply.connection, Interest::WRITABLE) }?;
    let mut written = 0;
    while written < reply.bytes.len() {
        let rest = &reply.bytes[written..];
        let sent = tokio::time::timeout(reply.stall_timeout, async {
            loop {
                let mut ready = connection.writable().await?;
                match ready.try_io(|inner| send_without_signal(inner.get_ref().as_fd(), rest)) {
                    Ok(result) => return result,
                    Err(_would_block) => continue,
                }
            }
        })
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        written += sent;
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
        let send_buffer: libc::c_int = 4096;
        // SAFETY: setsockopt reads one c_int from a live local.
        let set = unsafe {
            libc::setsockopt(
                ours.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&raw const send_buffer).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        assert_eq!(set, 0);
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
