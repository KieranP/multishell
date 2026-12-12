use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::{UnixListener, UnixStream};
use tokio::runtime::Handle;
use tokio::sync::watch;

use super::address::{MAX_PATH_LEN, bind, connect, new_socket};
use super::claim::SocketClaim;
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

type LineHandler = dyn Fn(String, &SocketReplyChannel<'_>) + Send + Sync;

/// Hands each line on a Unix socket, mode 0600, to its handler with the
/// connection to answer on. The handler runs on the runtime; it must not block.
pub(crate) struct UnixSocketServer {
    path: PathBuf,
    on_line: Arc<LineHandler>,
    listening: Mutex<Option<Listening>>,
}

/// Dropping it ends every task the server runs and lets the claim go.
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

    /// From inside a runtime. A crashed instance's socket is unlinked once no
    /// one holds the claim and a connect is refused. Idempotent.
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
        let (listener, claim) = listen_claimed(&self.path)?;
        let (stop, stopped) = watch::channel(());
        tokio::spawn(accept_connections(
            listener,
            Arc::clone(&self.on_line),
            stopped,
        ));
        *listening = Some(Listening { stop, claim });
        Ok(())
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
        let _ = std::fs::remove_file(&self.path);
        drop(claim);
    }
}

/// From inside a runtime: listens at `path`, its folder made if missing, with
/// the claim saying this process serves it. A crashed instance's socket is
/// unlinked once no one holds the claim and a connect is refused.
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
    let _ = std::fs::remove_file(path);
    Ok(())
}

/// Whether something listens at `path`; with no socket to ask with, it may.
pub(crate) fn is_listening(path: &Path) -> bool {
    has_listener(path).unwrap_or(true)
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
        Err(_) => Ok(false),
    }
}

/// The listening socket, at `path` with mode 0600. Bound beside the path and
/// renamed in, so the path is never briefly world-readable under the umask.
fn bind_and_listen(path: &Path) -> Result<OwnedFd, SocketFailure> {
    let mut staging = path.as_os_str().to_owned();
    staging.push(".b");
    let staging = PathBuf::from(staging);
    // The staging name is what binds, so its length is the limit; the
    // failure names the socket (Docs/develop/state-on-disk.md).
    if staging.as_os_str().as_bytes().len() > MAX_PATH_LEN {
        return Err(SocketFailure::new(SocketFailureKind::PathTooLong, path));
    }
    let socket = new_socket(&staging)?;
    let _ = std::fs::remove_file(&staging);
    bind(socket.as_fd(), &staging)?;
    let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600));
    if let Err(error) = std::fs::rename(&staging, path) {
        let _ = std::fs::remove_file(&staging);
        return Err(SocketFailure::from_io("rename", &error, path));
    }
    // Every pane's shell reports each command, and a backlog of sixteen
    // refused a burst while the app was busy.
    if let Err(errno) = rustix::net::listen(&socket, libc::SOMAXCONN) {
        let failure = SocketFailure::from_io("listen", &errno.into(), path);
        let _ = std::fs::remove_file(path);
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
    mut stopped: watch::Receiver<()>,
) {
    let lane = Arc::new(ReplyLane::new(Handle::current()));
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
                for line in buffer.append(&chunk[..count]) {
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
