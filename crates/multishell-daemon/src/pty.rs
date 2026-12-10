//! A pseudoterminal pair: the side a session reads and writes, and the path of
//! the side its program opens as its terminal.

use std::ffi::{CStr, CString, OsStr};
use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;

use rustix::io::FdFlags;
use rustix::pty::OpenptFlags;
use rustix::termios::{InputModes, OptionalActions, Winsize};

use crate::protocol::TerminalSize;

pub(crate) struct Pty {
    controller: OwnedFd,
    replica_path: CString,
}

impl Pty {
    /// Non-blocking on the controller's side, sized, and taking UTF-8 input.
    pub(crate) fn open(size: TerminalSize) -> io::Result<Pty> {
        let controller = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        // macOS's posix_openpt takes no O_CLOEXEC, so it is set straight after.
        rustix::io::fcntl_setfd(&controller, FdFlags::CLOEXEC)?;
        rustix::pty::grantpt(&controller)?;
        rustix::pty::unlockpt(&controller)?;
        let replica_path = rustix::pty::ptsname(&controller, Vec::new())?;
        rustix::io::ioctl_fionbio(&controller, true)?;
        take_utf8_input(&replica_path)?;
        let pty = Pty {
            controller,
            replica_path,
        };
        pty.resize(size)?;
        Ok(pty)
    }

    pub(crate) fn replica_path(&self) -> &CString {
        &self.replica_path
    }

    pub(crate) fn controller(&self) -> BorrowedFd<'_> {
        self.controller.as_fd()
    }

    pub(crate) fn into_controller(self) -> OwnedFd {
        self.controller
    }

    pub(crate) fn resize(&self, size: TerminalSize) -> io::Result<()> {
        resize(self.controller(), size)
    }
}

/// Backspace erases a whole character, as Ghostty sets it on both systems.
/// Set through the replica, as macOS refuses termios on a controller alone.
fn take_utf8_input(replica_path: &CStr) -> io::Result<()> {
    let replica = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(OsStr::from_bytes(replica_path.to_bytes()))?;
    let mut attributes = rustix::termios::tcgetattr(&replica)?;
    attributes.input_modes |= InputModes::IUTF8;
    rustix::termios::tcsetattr(&replica, OptionalActions::Now, &attributes)?;
    Ok(())
}

/// The kernel tells the program's foreground process group with SIGWINCH.
pub(crate) fn resize(controller: BorrowedFd<'_>, size: TerminalSize) -> io::Result<()> {
    let pixels = |cells: u16, cell: u32| u16::try_from(u32::from(cells) * cell).unwrap_or(u16::MAX);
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

    #[test]
    fn a_new_pty_has_the_size_it_was_opened_with() {
        let size = TerminalSize {
            columns: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        };
        let pty = Pty::open(size).unwrap();
        let read = rustix::termios::tcgetwinsize(pty.controller()).unwrap();
        assert_eq!((read.ws_col, read.ws_row), (100, 30));
        assert_eq!((read.ws_xpixel, read.ws_ypixel), (800, 480));
    }
}
