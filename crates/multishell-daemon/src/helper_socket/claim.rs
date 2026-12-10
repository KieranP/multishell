use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::error::{SocketFailure, SocketFailureKind};

/// An `fcntl` lock held while a server listens, dying with the process. The
/// file stays when dropped; see Docs/develop/state-on-disk.md.
#[derive(Debug)]
pub(crate) struct SocketClaim {
    _held: Option<OwnedFd>,
}

impl SocketClaim {
    /// Takes the claim, failing where a live process holds it: a connect
    /// alone cannot tell a live listener with a full backlog from a dead socket.
    pub(crate) fn take(socket: &Path) -> Result<Self, SocketFailure> {
        let Ok(file) = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(lock_path(socket))
        else {
            // A filesystem that will not lock leaves the connect probe to decide alone.
            return Ok(Self { _held: None });
        };
        let held = OwnedFd::from(file);
        // SAFETY: flock is plain data; all zeroes is a valid value.
        let mut record: libc::flock = unsafe { std::mem::zeroed() };
        record.l_type = libc::F_WRLCK as _;
        record.l_whence = libc::SEEK_SET as _;
        // SAFETY: fcntl reads one live flock for a descriptor `held` owns.
        if unsafe { libc::fcntl(held.as_raw_fd(), libc::F_SETLK, &raw const record) } == 0 {
            return Ok(Self { _held: Some(held) });
        }
        match io::Error::last_os_error().raw_os_error() {
            Some(libc::EAGAIN | libc::EACCES) => {
                Err(SocketFailure::new(SocketFailureKind::InUse, socket))
            }
            _ => Ok(Self { _held: None }),
        }
    }
}

/// Beside the socket, and never unlinked.
pub(crate) fn lock_path(socket: &Path) -> PathBuf {
    let mut path = socket.as_os_str().to_owned();
    path.push(".lock");
    PathBuf::from(path)
}
