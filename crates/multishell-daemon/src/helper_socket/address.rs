use std::fs::Permissions;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rustix::net::{AddressFamily, SendFlags, SocketAddrUnix, SocketType};
use tempfile::TempDir;

use super::descriptor::set_close_on_exec;
use super::error::{SocketFailure, SocketFailureKind};

/// Bytes `sun_path` holds less its terminator, the longest path the kernel is handed.
const MAX_ADDRESS_LEN: usize =
    size_of::<libc::sockaddr_un>() - offset_of!(libc::sockaddr_un, sun_path) - 1;
/// `TMPDIR` is long on a Mac, where it would leave little room for a socket's name.
const SHORT_FOLDER_PARENT: &str = "/tmp";

/// Whether a program that hands the kernel `path` as it is can connect to it.
pub(crate) fn fits_an_address(path: &Path) -> bool {
    path.as_os_str().as_bytes().len() <= MAX_ADDRESS_LEN
}

/// A path the kernel takes for a socket whose own is too long, through a link to its folder that
/// goes with this. See docs/develop/state-on-disk.md.
struct ShortPath {
    path: PathBuf,
    _folder: TempDir,
}

impl ShortPath {
    fn to(socket: &Path) -> io::Result<ShortPath> {
        let socket = std::path::absolute(socket)?;
        let (Some(folder), Some(name)) = (socket.parent(), socket.file_name()) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let short_folder = tempfile::Builder::new()
            .prefix("multishell-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir_in(SHORT_FOLDER_PARENT)?;
        let link = short_folder.path().join("s");
        symlink(folder, &link)?;
        Ok(ShortPath {
            path: link.join(name),
            _folder: short_folder,
        })
    }
}

/// `call` with the address of the socket at `path`, `operation` naming it in a failure.
fn at_address(
    path: &Path,
    operation: &'static str,
    call: impl FnOnce(&SocketAddrUnix) -> rustix::io::Result<()>,
) -> Result<(), SocketFailure> {
    let too_long = || SocketFailure::new(SocketFailureKind::PathTooLong, path);
    let short = match fits_an_address(path) {
        true => None,
        false => Some(ShortPath::to(path).map_err(|_| too_long())?),
    };
    let handed_over = short.as_ref().map_or(path, |short| &short.path);
    if !fits_an_address(handed_over) {
        return Err(too_long());
    }
    SocketAddrUnix::new(handed_over)
        .and_then(|address| call(&address))
        .map_err(|errno| SocketFailure::from_io(operation, &errno.into(), path))
}

/// A stream socket closed on exec, `path` naming it in a failure.
pub(super) fn new_socket(path: &Path) -> Result<OwnedFd, SocketFailure> {
    let socket = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None)
        .map_err(|errno| SocketFailure::from_io("socket", &errno.into(), path))?;
    // No SOCK_CLOEXEC on macOS, so a fork between the two calls still inherits it.
    set_close_on_exec(socket.as_fd());
    suppress_sigpipe(socket.as_fd());
    Ok(socket)
}

/// A write to a peer that has gone would otherwise kill the process with
/// SIGPIPE. Linux has no socket option for it; `send_without_signal` asks per call.
#[cfg(target_os = "macos")]
pub(super) fn suppress_sigpipe(socket: BorrowedFd<'_>) {
    let _unchanged = rustix::net::sockopt::set_socket_nosigpipe(socket, true);
}

#[cfg(target_os = "linux")]
pub(super) fn suppress_sigpipe(_socket: BorrowedFd<'_>) {}

#[cfg(target_os = "macos")]
const SEND_FLAGS: SendFlags = SendFlags::empty();
#[cfg(target_os = "linux")]
const SEND_FLAGS: SendFlags = SendFlags::NOSIGNAL;

/// One `send`, never raising SIGPIPE.
pub(super) fn send_without_signal(socket: BorrowedFd<'_>, bytes: &[u8]) -> io::Result<usize> {
    Ok(rustix::net::send(socket, bytes, SEND_FLAGS)?)
}

pub(super) fn connect(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    at_address(path, "connect", |address| {
        rustix::net::connect(socket, address)
    })
}

pub(super) fn bind(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    at_address(path, "bind", |address| rustix::net::bind(socket, address))
}

#[cfg(test)]
pub(super) mod tests {
    use multishell_test_support::scratch::short_scratch_dir;

    use super::*;

    /// Makes the folders, no name longer than one may be.
    pub(crate) fn folder_of_length(scratch: &Path, length: usize) -> PathBuf {
        let mut folder = scratch.to_path_buf();
        while folder.as_os_str().len() < length {
            let left = length - folder.as_os_str().len();
            folder.push("d".repeat(left.saturating_sub(1).clamp(1, 100)));
        }
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_short_path_leads_to_the_long_one_in_a_private_folder_that_goes_with_it() {
        let scratch = short_scratch_dir("address");
        let folder = folder_of_length(scratch.path(), 150);
        std::fs::write(folder.join("sock"), "here").unwrap();

        let short = ShortPath::to(&folder.join("sock")).unwrap();

        assert!(fits_an_address(&short.path));
        assert_eq!(std::fs::read(&short.path).unwrap(), b"here");
        let private = short._folder.path().to_path_buf();
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        drop(short);
        assert!(!private.exists());
        assert!(folder.join("sock").exists());
    }
}
