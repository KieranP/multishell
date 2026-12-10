use std::ffi::CStr;
use std::io;
use std::os::fd::{FromRawFd, OwnedFd};

use tokio::io::Interest;

use super::{ExitWatch, Spawn, check};

/// The shell nearly every distribution gives a new account.
pub(super) const DEFAULT_SHELL: &str = "/bin/bash";

/// A session of its own, every signal at its default and none blocked. With no
/// close-by-default flag, every descriptor the daemon opens is close-on-exec.
pub(super) const SPAWN_FLAGS: libc::c_short = libc::POSIX_SPAWN_SETSID
    | libc::POSIX_SPAWN_SETSIGDEF as libc::c_short
    | libc::POSIX_SPAWN_SETSIGMASK as libc::c_short;

/// A program with no terminal needs nothing `SPAWN_FLAGS` does not already ask.
pub(super) const DETACHED_SPAWN_FLAGS: libc::c_short = SPAWN_FLAGS;

/// glibc starts the session before the file actions, so the replica they
/// open becomes the controlling terminal.
pub(super) fn spawn_in_new_session(spawn: &Spawn<'_>, _replica_path: &CStr) -> io::Result<i32> {
    let mut pid = 0;
    check(spawn.run(&mut pid))?;
    Ok(pid)
}

/// Both ends closed on exec, so no other child inherits them.
pub(super) fn close_on_exec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: pipe2 writes two live ints.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pipe2 returned two fresh descriptors nothing else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) })
}

/// A pidfd, readable once `pid` exits; `None` for a pid already gone.
pub(super) fn exit_watch(pid: i32) -> io::Result<Option<ExitWatch>> {
    // SAFETY: pidfd_open takes a pid and flags, no pointers.
    let descriptor = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if descriptor < 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(None);
        }
        return Err(error);
    }
    // SAFETY: pidfd_open returned a fresh descriptor nothing else owns.
    let pidfd = unsafe { OwnedFd::from_raw_fd(descriptor as i32) };
    // SAFETY: the watch owns the pidfd, so it stays open while registered.
    let watch = unsafe { ExitWatch::register_with_interest(pidfd, Interest::READABLE) }?;
    Ok(Some(watch))
}
