use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::FlockOperation;
use rustix::io::Errno;
use rustix::process::{Flock, FlockType};

use super::error::{SocketFailure, SocketFailureKind};

/// An `fcntl` lock held while a server listens, dying with the process. The
/// file stays when dropped; see docs/develop/state-on-disk.md.
#[derive(Debug)]
pub(crate) struct SocketClaim {
    _held: Option<OwnedFd>,
}

impl SocketClaim {
    /// Takes the claim, failing where a live process holds it: a connect
    /// alone cannot tell a live listener with a full backlog from a dead socket.
    pub(super) fn take(socket: &Path) -> Result<Self, SocketFailure> {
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
        match rustix::fs::fcntl_lock(&held, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Self { _held: Some(held) }),
            Err(Errno::AGAIN | Errno::ACCESS) => {
                Err(SocketFailure::new(SocketFailureKind::InUse, socket))
            }
            Err(_) => Ok(Self { _held: None }),
        }
    }
}

/// Asks without taking the claim or making its file. Never of a socket this process serves: closing
/// any descriptor of the file lets go of the process's own lock.
pub(super) fn is_claimed_by_another_process(socket: &Path) -> bool {
    let Ok(file) = File::open(lock_path(socket)) else {
        return false;
    };
    let whole_file = Flock::from(FlockType::WriteLock);
    rustix::process::fcntl_getlk(&file, &whole_file).is_ok_and(|holder| holder.is_some())
}

/// Beside the socket, and never unlinked.
pub(super) fn lock_path(socket: &Path) -> PathBuf {
    let mut path = socket.as_os_str().to_owned();
    path.push(".lock");
    PathBuf::from(path)
}

#[cfg(test)]
pub(super) mod tests {
    use std::io::Read;
    use std::process::{Child, Command, Stdio};

    use multishell_subprocess::executable::find_on_own_path;

    use super::*;

    const HOLD_LOCK: &str = "import fcntl, sys, time
handle = open(sys.argv[1], 'w')
fcntl.lockf(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
print('held', flush=True)
time.sleep(60)
";

    pub(crate) fn python() -> Option<PathBuf> {
        find_on_own_path("python3")
    }

    /// Another process, as one's own record locks never conflict with each other.
    pub(crate) struct ClaimHeldElsewhere(Child);

    impl ClaimHeldElsewhere {
        /// `None` where there is no python to hold it.
        pub(crate) fn on(socket: &Path) -> Option<ClaimHeldElsewhere> {
            let mut holder = Command::new(python()?)
                .args(["-c", HOLD_LOCK])
                .arg(lock_path(socket))
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut announced = [0u8; 4];
            let said = holder.stdout.as_mut().unwrap();
            said.read_exact(&mut announced).unwrap();
            assert_eq!(&announced, b"held");
            Some(ClaimHeldElsewhere(holder))
        }
    }

    impl Drop for ClaimHeldElsewhere {
        fn drop(&mut self) {
            self.0.kill().unwrap();
            self.0.wait().unwrap();
        }
    }
}
