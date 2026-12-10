use std::os::fd::{AsRawFd, BorrowedFd};

pub(super) fn set_nonblocking(descriptor: BorrowedFd<'_>) {
    let fd = descriptor.as_raw_fd();
    // SAFETY: fcntl on a descriptor the borrow keeps open.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

/// A session's shell is forked with no descriptor sweep, so one left open
/// across exec lives as long as the shell does.
pub(super) fn set_close_on_exec(descriptor: BorrowedFd<'_>) {
    // SAFETY: fcntl on a descriptor the borrow keeps open.
    unsafe {
        libc::fcntl(descriptor.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
    }
}

#[cfg(test)]
pub(super) fn closes_on_exec(descriptor: BorrowedFd<'_>) -> bool {
    // SAFETY: fcntl on a descriptor the borrow keeps open.
    unsafe { libc::fcntl(descriptor.as_raw_fd(), libc::F_GETFD) & libc::FD_CLOEXEC != 0 }
}
