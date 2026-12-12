use std::os::fd::BorrowedFd;

use rustix::io::FdFlags;

pub(super) fn set_nonblocking(descriptor: BorrowedFd<'_>) {
    let _unchanged = rustix::io::ioctl_fionbio(descriptor, true);
}

/// A session's shell is forked with no descriptor sweep, so one left open
/// across exec lives as long as the shell does.
pub(super) fn set_close_on_exec(descriptor: BorrowedFd<'_>) {
    let _unchanged = rustix::io::fcntl_setfd(descriptor, FdFlags::CLOEXEC);
}

#[cfg(test)]
pub(super) fn closes_on_exec(descriptor: BorrowedFd<'_>) -> bool {
    rustix::io::fcntl_getfd(descriptor).is_ok_and(|flags| flags.contains(FdFlags::CLOEXEC))
}
