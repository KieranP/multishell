//! Whether this process has a terminal, which a program it starts could then prompt on.

use std::os::fd::OwnedFd;

use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;

/// Asked anew for each program: a session's leader gains a terminal by opening one.
pub(crate) fn may_have_controlling_terminal() -> bool {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOCTTY;
    may_be_there(&rustix::fs::open("/dev/tty", flags, Mode::empty()))
}

/// Any other failure, as with no descriptor left, says nothing of the terminal.
fn may_be_there(opened: &rustix::io::Result<OwnedFd>) -> bool {
    !matches!(opened, Err(Errno::NXIO))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_answer_for_no_terminal_says_there_is_none() {
        let opened = std::fs::File::open("/dev/null").unwrap();

        assert!(!may_be_there(&Err(Errno::NXIO)));
        assert!(may_be_there(&Err(Errno::MFILE)));
        assert!(may_be_there(&Err(Errno::ACCESS)));
        assert!(may_be_there(&Ok(OwnedFd::from(opened))));
    }
}
