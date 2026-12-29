use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::{UnixListener, UnixStream};
use tokio::runtime::Handle;
use tokio::sync::watch;

use super::address::{bind, connect, new_socket};
use super::claim::{SocketClaim, is_claimed_by_another_process};
use super::descriptor::set_nonblocking;
use super::error::{SocketFailure, SocketFailureKind};
use super::line_buffer::LineBuffer;
use super::reply::{ReplyLane, SocketReplyChannel};

/// A connection that sends more than this without a newline is not speaking
/// the protocol and is dropped.
pub const MAX_LINE_LEN: usize = 64 * 1024;

/// How long accepting pauses when there is no descriptor to accept with.
/// Retrying at once spins a core against a backlog that never clears.
const RESOURCE_BACKOFF: Duration = Duration::from_millis(250);

const READ_CHUNK: usize = 4096;

const THREAD_NAME: &str = "multishell-helper-socket";

type LineHandler = dyn Fn(String, &SocketReplyChannel<'_>) + Send + Sync;

/// Hands each line on a Unix socket, mode 0600, to its handler with the connection to answer on.
/// The handler runs on the one thread that reads every connection; it must not block.
pub(crate) struct UnixSocketServer {
    path: PathBuf,
    on_line: Arc<LineHandler>,
    listening: Mutex<Option<Listening>>,
}

/// Dropping it ends the server's thread and lets the claim go.
struct Listening {
    stop: watch::Sender<()>,
    claim: SocketClaim,
}

impl UnixSocketServer {
    pub(crate) fn new(
        path: impl Into<PathBuf>,
        on_line: impl Fn(String, &SocketReplyChannel<'_>) + Send + Sync + 'static,
    ) -> Self {
        Self {
            path: path.into(),
            on_line: Arc::new(on_line),
            listening: Mutex::new(None),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// From inside a runtime, which writes the replies. A crashed instance's socket is unlinked
    /// once no one holds the claim and a connect is refused. Idempotent.
    pub(crate) fn start(&self) -> Result<(), SocketFailure> {
        let mut listening = self
            .listening
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // The probe would find this instance answering, read it as another, and
        // the failure would let go of a claim still needed.
        if listening.is_some() {
            return Ok(());
        }
        let (stop, stopped) = watch::channel(());
        let claim = self.listen_on_own_thread(stopped)?;
        *listening = Some(Listening { stop, claim });
        Ok(())
    }

    /// A thread of its own, as two reports sent in turn come on two connections, which a runtime of
    /// several threads, or a busy one, handles in either order.
    fn listen_on_own_thread(
        &self,
        stopped: watch::Receiver<()>,
    ) -> Result<SocketClaim, SocketFailure> {
        let (claimed, claim) = mpsc::channel();
        let path = self.path.clone();
        let on_line = Arc::clone(&self.on_line);
        let replies = Handle::current();
        std::thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || serve(&path, on_line, replies, stopped, &claimed))
            .map_err(|error| not_served(&error, &self.path))?;
        let ended_unsaid = |_| Err(not_served(&io::ErrorKind::BrokenPipe.into(), &self.path));
        claim.recv().unwrap_or_else(ended_unsaid)
    }

    /// The claim goes after the file, so a launch in between finds nothing to
    /// probe rather than this instance answering on its way out.
    pub(crate) fn stop(&self) {
        let listening = self
            .listening
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(Listening { stop, claim }) = listening else {
            return;
        };
        drop(stop);
        let _already_gone = std::fs::remove_file(&self.path);
        drop(claim);
    }
}

/// Until `stopped`, once `claimed` is told whether it listens.
fn serve(
    path: &Path,
    on_line: Arc<LineHandler>,
    replies: Handle,
    stopped: watch::Receiver<()>,
    claimed: &mpsc::Sender<Result<SocketClaim, SocketFailure>>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(error) => {
            let _starter_gone = claimed.send(Err(not_served(&error, path)));
            return;
        }
    };
    runtime.block_on(async {
        match listen_claimed(path) {
            Ok((listener, claim)) => {
                let _starter_gone = claimed.send(Ok(claim));
                accept_connections(listener, on_line, replies, stopped).await;
            }
            Err(failure) => {
                let _starter_gone = claimed.send(Err(failure));
            }
        }
    });
}

fn not_served(error: &io::Error, path: &Path) -> SocketFailure {
    SocketFailure::from_io("serve", error, path)
}

/// From inside a runtime: listens at `path`, under a claim saying this process serves it. A crashed
/// instance's socket goes once no one holds the claim.
pub(crate) fn listen_claimed(path: &Path) -> Result<(UnixListener, SocketClaim), SocketFailure> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .map_err(|error| SocketFailure::from_io("create directory", &error, directory))?;
    }
    // A start that fails drops the claim before the failure is reported:
    // it is not listening, and a claim would say the opposite.
    let claim = SocketClaim::take(path)?;
    probe_and_unlink_stale(path)?;
    let listener = bind_and_listen(path)?;
    set_nonblocking(listener.as_fd());
    let listener = UnixListener::from_std(listener.into())
        .map_err(|error| SocketFailure::from_io("listen", &error, path))?;
    Ok((listener, claim))
}

fn probe_and_unlink_stale(path: &Path) -> Result<(), SocketFailure> {
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    if has_listener(path)? {
        return Err(SocketFailure::new(SocketFailureKind::InUse, path));
    }
    // Refused, or not a socket at all, and the claim is ours: nobody is behind it.
    let _bind_says_why = std::fs::remove_file(path);
    Ok(())
}

/// Whether another process serves `path`; with no socket to ask with, it may. The claim is asked
/// first, as macOS refuses a connect to a live listener with a full backlog.
pub(crate) fn is_served_elsewhere(path: &Path) -> bool {
    is_claimed_by_another_process(path) || has_listener(path).unwrap_or(true)
}

fn has_listener(path: &Path) -> Result<bool, SocketFailure> {
    let probe = new_socket(path)?;
    // Non-blocking, as Linux waits out a full backlog where macOS refuses it.
    set_nonblocking(probe.as_fd());
    match connect(probe.as_fd(), path) {
        Ok(())
        | Err(SocketFailure {
            kind:
                SocketFailureKind::System {
                    errno: libc::EAGAIN | libc::EINPROGRESS,
                    ..
                },
            ..
        }) => Ok(true),
        Err(failure) if failure.kind == SocketFailureKind::PathTooLong => Err(failure),
        Err(_) => Ok(false),
    }
}

/// The listening socket, at `path` with mode 0600. Bound beside the path and
/// renamed in, so the path is never briefly world-readable under the umask.
fn bind_and_listen(path: &Path) -> Result<OwnedFd, SocketFailure> {
    let mut staging = path.as_os_str().to_owned();
    staging.push(".b");
    let staging = PathBuf::from(staging);
    let socket = new_socket(path)?;
    let _none_left = std::fs::remove_file(&staging);
    // The staging file is no concern of who reads the failure.
    bind(socket.as_fd(), &staging).map_err(|failure| SocketFailure::new(failure.kind, path))?;
    let placed = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600))
        .map_err(|error| SocketFailure::from_io("restrict", &error, path))
        .and_then(|()| {
            std::fs::rename(&staging, path)
                .map_err(|error| SocketFailure::from_io("rename", &error, path))
        });
    if let Err(failure) = placed {
        let _left_behind = std::fs::remove_file(&staging);
        return Err(failure);
    }
    // Every pane's shell reports each command, and a backlog of sixteen
    // refused a burst while the app was busy.
    if let Err(errno) = rustix::net::listen(&socket, libc::SOMAXCONN) {
        let failure = SocketFailure::from_io("listen", &errno.into(), path);
        let _left_behind = std::fs::remove_file(path);
        return Err(failure);
    }
    Ok(socket)
}

impl Drop for UnixSocketServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Out of descriptors or memory: the pending connection stays in the backlog,
/// so accepting again at once spins.
fn backs_off(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM)
    )
}

async fn accept_connections(
    listener: UnixListener,
    on_line: Arc<LineHandler>,
    replies: Handle,
    mut stopped: watch::Receiver<()>,
) {
    loop {
        let accepted = tokio::select! {
            _ = stopped.changed() => return,
            accepted = listener.accept() => accepted,
        };
        match accepted {
            Ok((connection, _)) => {
                tokio::spawn(read_lines(
                    connection,
                    Arc::clone(&on_line),
                    replies.clone(),
                    stopped.clone(),
                ));
            }
            Err(error) if backs_off(&error) => tokio::select! {
                _ = stopped.changed() => return,
                () = tokio::time::sleep(RESOURCE_BACKOFF) => {}
            },
            Err(_) => {}
        }
    }
}

async fn read_lines(
    mut connection: UnixStream,
    on_line: Arc<LineHandler>,
    replies: Handle,
    mut stopped: watch::Receiver<()>,
) {
    let lane = Arc::new(ReplyLane::new(replies));
    let mut buffer = LineBuffer::new();
    let mut chunk = [0u8; READ_CHUNK];
    loop {
        let read = tokio::select! {
            _ = stopped.changed() => return,
            read = connection.read(&mut chunk) => read,
        };
        let channel = SocketReplyChannel {
            connection: connection.as_fd(),
            lane: &lane,
        };
        match read {
            Ok(0) => {
                // A client that wrote one line and closed without a newline still meant it.
                if let Some(rest) = buffer.take_rest() {
                    on_line(rest, &channel);
                }
                return;
            }
            Ok(count) => {
                for line in buffer.append(chunk.get(..count).unwrap_or_default()) {
                    on_line(line, &channel);
                }
                if buffer.pending_len() > MAX_LINE_LEN {
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests;
