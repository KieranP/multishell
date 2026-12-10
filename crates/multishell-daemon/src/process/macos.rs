use std::ffi::CStr;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use tokio::io::Interest;

use super::{ExitWatch, Spawn};

/// zsh has been macOS's shell for new accounts since Catalina.
pub(super) const DEFAULT_SHELL: &str = "/bin/zsh";

/// An exec in place of the forked child, every signal at its default and none
/// blocked, and every descriptor but the three handed on closed.
pub(super) const SPAWN_FLAGS: libc::c_short = libc::POSIX_SPAWN_SETEXEC as libc::c_short
    | libc::POSIX_SPAWN_SETSIGDEF as libc::c_short
    | libc::POSIX_SPAWN_SETSIGMASK as libc::c_short
    | libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short;

/// From `<spawn.h>`; the libc crate leaves it out on Apple targets.
const POSIX_SPAWN_SETSID: libc::c_short = 0x0400;

/// A program with no terminal: a session of its own, signals as `SPAWN_FLAGS`
/// leaves them, and only the three standard descriptors handed on.
pub(super) const DETACHED_SPAWN_FLAGS: libc::c_short = POSIX_SPAWN_SETSID
    | libc::POSIX_SPAWN_SETSIGDEF as libc::c_short
    | libc::POSIX_SPAWN_SETSIGMASK as libc::c_short
    | libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short;

const ERROR_NUMBER_SIZE: usize = size_of::<libc::c_int>();

/// `POSIX_SPAWN_SETSID` leaves XNU's session with no terminal; the forked child
/// takes the replica, then execs by posix_spawn. Docs/develop/rust-port.md.
pub(super) fn spawn_in_new_session(spawn: &Spawn<'_>, replica_path: &CStr) -> io::Result<i32> {
    let (failure_reader, failure_writer) = close_on_exec_pipe()?;
    // SAFETY: the child makes only system calls on what was built before the
    // fork, then execs or exits.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid == 0 {
        let error = match take_terminal(replica_path) {
            Ok(()) => spawn.run(&mut 0),
            Err(error) => error,
        };
        let bytes = error.to_ne_bytes();
        // SAFETY: writes from a live buffer, then ends the child without unwinding.
        unsafe {
            libc::write(
                failure_writer.as_raw_fd(),
                bytes.as_ptr().cast(),
                bytes.len(),
            );
            libc::_exit(127);
        }
    }
    drop(failure_writer);
    let mut bytes = [0; ERROR_NUMBER_SIZE];
    // The exec closes the writer, so an empty read is a started program.
    let read = loop {
        // SAFETY: reads into a live buffer of the length given.
        let read = unsafe {
            libc::read(
                failure_reader.as_raw_fd(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
            )
        };
        if read >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            break read;
        }
    };
    if read == ERROR_NUMBER_SIZE as isize {
        let mut status = 0;
        // SAFETY: reaps the child that reported, writing one live int.
        unsafe { libc::waitpid(pid, &raw mut status, 0) };
        return Err(io::Error::from_raw_os_error(i32::from_ne_bytes(bytes)));
    }
    Ok(pid)
}

/// In the forked child: a new session whose controlling terminal is the
/// replica, or the error number of the call that failed.
fn take_terminal(replica_path: &CStr) -> Result<(), libc::c_int> {
    // SAFETY: setsid, open and ioctl are async-signal-safe and read only the
    // path, which was built before the fork.
    unsafe {
        if libc::setsid() < 0 {
            return Err(*libc::__error());
        }
        let replica = libc::open(replica_path.as_ptr(), libc::O_RDWR);
        if replica < 0 || libc::ioctl(replica, libc::TIOCSCTTY.into(), 0) < 0 {
            return Err(*libc::__error());
        }
    }
    Ok(())
}

/// macOS has no pipe2. Cost: a fork on another thread between the two calls
/// hands its program the writer, and the spawn waits until that program exits.
pub(super) fn close_on_exec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: pipe writes two live ints.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pipe returned two fresh descriptors nothing else owns.
    let ends = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
    for end in [&ends.0, &ends.1] {
        // SAFETY: fcntl takes a live descriptor and an int flag.
        if unsafe { libc::fcntl(end.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(ends)
}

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
