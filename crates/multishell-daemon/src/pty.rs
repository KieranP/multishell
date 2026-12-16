//! A pseudoterminal pair: the side a session reads and writes, and the side
//! its program takes as its terminal.

use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use rustix::termios::{InputModes, OptionalActions, Winsize};

use crate::process::pty_error;
use crate::protocol::TerminalSize;

/// XNU's kernel-internal EREDRIVEOPEN, "open again", which a pty's open now
/// and then returns to us; one run in four of the sessions suite met it.
const OPEN_AGAIN: i32 = -6;
const OPEN_ATTEMPTS: usize = 5;

/// The controller to keep, non-blocking, and the replica to start the program
/// on, sized and taking UTF-8 input. From inside a runtime, as pty-process asks of one.
pub(crate) fn open(size: TerminalSize) -> io::Result<(OwnedFd, pty_process::Pts)> {
    let (controller, replica) = open_pair()?;
    take_utf8_input(replica.as_fd())?;
    resize(controller.as_fd(), size)?;
    Ok((controller.into(), replica))
}

fn open_pair() -> io::Result<(pty_process::Pty, pty_process::Pts)> {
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

/// Backspace erases a whole character, as Ghostty sets it on both systems.
/// Set through the replica, as macOS refuses termios on a controller alone.
fn take_utf8_input(replica: BorrowedFd<'_>) -> io::Result<()> {
    let mut attributes = rustix::termios::tcgetattr(replica)?;
    attributes.input_modes |= InputModes::IUTF8;
    rustix::termios::tcsetattr(replica, OptionalActions::Now, &attributes)?;
    Ok(())
}

/// The kernel tells the program's foreground process group with SIGWINCH.
pub(crate) fn resize(controller: BorrowedFd<'_>, size: TerminalSize) -> io::Result<()> {
    let pixels = |cells: u16, cell: u32| {
        u16::try_from(u32::from(cells).saturating_mul(cell)).unwrap_or(u16::MAX)
    };
    rustix::termios::tcsetwinsize(
        controller,
        Winsize {
            ws_row: size.rows,
            ws_col: size.columns,
            ws_xpixel: pixels(size.columns, size.cell_width),
            ws_ypixel: pixels(size.rows, size.cell_height),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_new_pty_has_the_size_it_was_opened_with() {
        let size = TerminalSize {
            columns: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        };
        let (controller, _replica) = open(size).unwrap();
        let read = rustix::termios::tcgetwinsize(&controller).unwrap();
        assert_eq!((read.ws_col, read.ws_row), (100, 30));
        assert_eq!((read.ws_xpixel, read.ws_ypixel), (800, 480));
    }

    #[tokio::test]
    async fn a_cell_too_wide_to_count_in_pixels_tells_the_widest_window_rather_than_failing() {
        let size = TerminalSize {
            columns: 100,
            rows: 30,
            cell_width: u32::MAX,
            cell_height: 16,
        };
        let (controller, _replica) = open(size).unwrap();
        let read = rustix::termios::tcgetwinsize(&controller).unwrap();
        assert_eq!((read.ws_xpixel, read.ws_ypixel), (u16::MAX, 480));
    }
}
