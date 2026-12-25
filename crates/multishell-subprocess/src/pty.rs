//! A new pseudoterminal pair, and what goes wrong with one as an `io::Error`.

use std::io;

pub use pty_process::Pts;

/// XNU's kernel-internal EREDRIVEOPEN, "open again", which a pty's open now
/// and then returns to us; one run in four of the sessions suite met it.
const OPEN_AGAIN: i32 = -6;
const OPEN_ATTEMPTS: usize = 5;

/// The controller, non-blocking, and the replica a program is started on. From
/// inside a runtime, as pty-process asks of one.
pub fn open_pair() -> io::Result<(pty_process::Pty, Pts)> {
    let mut attempt = 1;
    loop {
        match pty_process::open().map_err(pty_error) {
            Err(error) if error.raw_os_error() == Some(OPEN_AGAIN) && attempt < OPEN_ATTEMPTS => {
                attempt += 1;
            }
            opened => return opened,
        }
    }
}

pub(crate) fn pty_error(error: pty_process::Error) -> io::Error {
    match error {
        pty_process::Error::Io(error) => error,
        pty_process::Error::Rustix(errno) => errno.into(),
        other => io::Error::other(other.to_string()),
    }
}
