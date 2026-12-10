use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::{Duration, Instant};

/// The time a whole exchange on a socket has, waited out in `poll` on a
/// non-blocking descriptor: a blocking call's own limit restarts on every byte.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline {
    pub(crate) timeout: Duration,
    end: Instant,
}

impl Deadline {
    pub(crate) fn after(timeout: Duration) -> Self {
        Self {
            timeout,
            end: Instant::now() + timeout,
        }
    }

    pub(crate) fn is_past(&self) -> bool {
        Instant::now() >= self.end
    }

    /// `false` once the time is up before `socket` is ready for `events`.
    pub(crate) fn wait_until_ready(&self, socket: BorrowedFd<'_>, events: libc::c_short) -> bool {
        let remaining = self.end.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        let mut poller = libc::pollfd {
            fd: socket.as_raw_fd(),
            events,
            revents: 0,
        };
        let milliseconds = i32::try_from(remaining.as_millis()).unwrap_or(i32::MAX - 1) + 1;
        // SAFETY: poll reads and writes one live pollfd.
        unsafe { libc::poll(&raw mut poller, 1, milliseconds) != 0 }
    }
}
