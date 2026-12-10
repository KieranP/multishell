use std::io;
use std::mem;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::descriptor::set_close_on_exec;
use super::error::{SocketFailure, SocketFailureKind};

/// Bytes a socket path may have: `sun_path` less its terminator.
pub(crate) const MAX_PATH_LEN: usize = {
    // SAFETY: sockaddr_un is plain bytes; all zeroes is a valid value.
    let address: libc::sockaddr_un = unsafe { mem::zeroed() };
    address.sun_path.len() - 1
};

const ADDRESS_LEN: libc::socklen_t = mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;

fn address(path: &Path) -> Result<libc::sockaddr_un, SocketFailure> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() > MAX_PATH_LEN {
        return Err(SocketFailure::new(SocketFailureKind::PathTooLong, path));
    }
    // SAFETY: sockaddr_un is plain bytes; all zeroes is a valid value.
    let mut address: libc::sockaddr_un = unsafe { mem::zeroed() };
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (slot, byte) in address.sun_path.iter_mut().zip(bytes) {
        *slot = *byte as libc::c_char;
    }
    Ok(address)
}

/// A stream socket closed on exec, `path` naming it in a failure.
pub(crate) fn new_socket(path: &Path) -> Result<OwnedFd, SocketFailure> {
    // SAFETY: socket takes no pointers.
    let descriptor = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if descriptor < 0 {
        return Err(SocketFailure::last_os_error("socket", path));
    }
    // SAFETY: socket returned a fresh descriptor nothing else owns.
    let socket = unsafe { OwnedFd::from_raw_fd(descriptor) };
    // No SOCK_CLOEXEC on macOS, so a fork between the two calls still inherits it.
    set_close_on_exec(socket.as_fd());
    suppress_sigpipe(socket.as_fd());
    Ok(socket)
}

/// A write to a peer that has gone would otherwise kill the process with
/// SIGPIPE. Linux has no socket option for it; `send_without_signal` asks per call.
#[cfg(target_os = "macos")]
pub(crate) fn suppress_sigpipe(socket: BorrowedFd<'_>) {
    let on: libc::c_int = 1;
    // SAFETY: setsockopt reads one c_int from a live local.
    unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_NOSIGPIPE,
            (&raw const on).cast(),
            mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn suppress_sigpipe(_socket: BorrowedFd<'_>) {}

#[cfg(target_os = "macos")]
const SEND_FLAGS: libc::c_int = 0;
#[cfg(target_os = "linux")]
const SEND_FLAGS: libc::c_int = libc::MSG_NOSIGNAL;

/// One `send`, never raising SIGPIPE.
pub(crate) fn send_without_signal(socket: BorrowedFd<'_>, bytes: &[u8]) -> io::Result<usize> {
    // SAFETY: send reads `bytes.len()` bytes from a live slice.
    let sent = unsafe {
        libc::send(
            socket.as_raw_fd(),
            bytes.as_ptr().cast(),
            bytes.len(),
            SEND_FLAGS,
        )
    };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(sent as usize)
}

pub(crate) fn connect(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    let address = address(path)?;
    // SAFETY: connect reads ADDRESS_LEN bytes of a live sockaddr_un.
    let result =
        unsafe { libc::connect(socket.as_raw_fd(), (&raw const address).cast(), ADDRESS_LEN) };
    if result != 0 {
        return Err(SocketFailure::last_os_error("connect", path));
    }
    Ok(())
}

pub(crate) fn bind(socket: BorrowedFd<'_>, path: &Path) -> Result<(), SocketFailure> {
    let address = address(path)?;
    // SAFETY: bind reads ADDRESS_LEN bytes of a live sockaddr_un.
    let result =
        unsafe { libc::bind(socket.as_raw_fd(), (&raw const address).cast(), ADDRESS_LEN) };
    if result != 0 {
        return Err(SocketFailure::last_os_error("bind", path));
    }
    Ok(())
}
