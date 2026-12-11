use std::os::fd::BorrowedFd;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec};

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
    pub(crate) fn wait_until_ready(&self, socket: BorrowedFd<'_>, events: PollFlags) -> bool {
        let remaining = self.end.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        // Past the end, never short of it; a time too long to say waits for good.
        let timeout = Timespec::try_from(remaining + Duration::from_millis(1)).ok();
        let mut pollers = [PollFd::from_borrowed_fd(socket, events)];
        // An interrupted wait reads as ready: the caller's next call finds out.
        !matches!(rustix::event::poll(&mut pollers, timeout.as_ref()), Ok(0))
    }
}
