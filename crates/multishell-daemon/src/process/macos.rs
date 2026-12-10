use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use tokio::io::Interest;

use super::ExitWatch;

/// zsh has been macOS's shell for new accounts since Catalina.
pub(super) const DEFAULT_SHELL: &str = "/bin/zsh";

/// `POSIX_SPAWN_SETSID`, which the libc crate leaves out for Darwin.
const POSIX_SPAWN_SETSID: libc::c_short = 0x0400;

/// A session of its own, every signal at its default and none blocked, and
/// every descriptor but the three handed on closed in the child.
pub(super) const SPAWN_FLAGS: libc::c_short = POSIX_SPAWN_SETSID
    | libc::POSIX_SPAWN_SETSIGDEF as libc::c_short
    | libc::POSIX_SPAWN_SETSIGMASK as libc::c_short
    | libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short;

/// A kqueue that turns readable once `pid` exits, `None` for a pid already gone.
pub(super) fn exit_watch(pid: i32) -> io::Result<Option<ExitWatch>> {
    // SAFETY: kqueue takes no pointers.
    let queue = unsafe { libc::kqueue() };
    if queue < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: kqueue returned a fresh descriptor nothing else owns.
    let queue = unsafe { OwnedFd::from_raw_fd(queue) };
    let change = libc::kevent {
        ident: pid as usize,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    // SAFETY: kevent reads one live change and writes no events.
    let result = unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            &raw const change,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        )
    };
    if result != 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(None);
        }
        return Err(error);
    }
    // SAFETY: the watch owns the queue, so it stays open while registered.
    // Readable only: kqueue refuses a write filter on another kqueue.
    let watch = unsafe { ExitWatch::register_with_interest(queue, Interest::READABLE) }?;
    Ok(Some(watch))
}
