use std::io;
use std::mem::{offset_of, size_of};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rustix::net::{AddressFamily, SendFlags, SocketAddrUnix, SocketType};

use super::descriptor::set_close_on_exec;
use super::error::{SocketFailure, SocketFailureKind};

/// Bytes a socket path may have: `sun_path` less its terminator.
pub(crate) const MAX_PATH_LEN: usize =
    size_of::<libc::sockaddr_un>() - offset_of!(libc::sockaddr_un, sun_path) - 1;

fn address(path: &Path) -> Result<SocketAddrUnix, SocketFailure> {
    if path.as_os_str().as_bytes().len() > MAX_PATH_LEN {
        return Err(SocketFailure::new(SocketFailureKind::PathTooLong, path));
    }
    SocketAddrUnix::new(path)
        .map_err(|errno| SocketFailure::from_io("address", &errno.into(), path))
}

/// A stream socket closed on exec, `path` naming it in a failure.
pub(crate) fn new_socket(path: &Path) -> Result<OwnedFd, SocketFailure> {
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
pub(crate) fn suppress_sigpipe(socket: BorrowedFd<'_>) {
    let _unchanged = rustix::net::sockopt::set_socket_nosigpipe(socket, true);
}

#[cfg(target_os = "linux")]
pub(crate) fn suppress_sigpipe(_socket: BorrowedFd<'_>) {}

#[cfg(target_os = "macos")]
const SEND_FLAGS: SendFlags = SendFlags::empty();
#[cfg(target_os = "linux")]
const SEND_FLAGS: SendFlags = SendFlags::NOSIGNAL;

/// One `send`, never raising SIGPIPE.
pub(crate) fn send_without_signal(socket: BorrowedFd<'_>, bytes: &[u8]) -> io::Result<usize> {
    Ok(rustix::net::send(socket, bytes, SEND_FLAGS)?)
}

pub(crate) fn connect(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    rustix::net::connect(socket, &address(path)?)
        .map_err(|errno| SocketFailure::from_io("connect", &errno.into(), path))
}

pub(crate) fn bind(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    rustix::net::bind(socket, &address(path)?)
        .map_err(|errno| SocketFailure::from_io("bind", &errno.into(), path))
}
