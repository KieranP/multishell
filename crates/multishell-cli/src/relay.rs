//! `relay`: one per bash shell, reporting each command its hooks write down a
//! pipe, so a command costs no helper launch.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsFd, AsRawFd};

use crate::Environment;
use crate::command_options::CommandOptions;
use crate::reports::{
    COMMAND_FINISHED, COMMAND_STARTED, report_command_finished, report_command_started,
};
use crate::usage_error::Outcome;

pub(crate) const RELAY: &str = "relay";
/// Started at the prompt, it shares the shell's process group: a Ctrl-C or
/// Ctrl-Z there reaches it too, and a hang-up comes before the last lines.
const IGNORED_SIGNALS: [libc::c_int; 7] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTSTP,
    libc::SIGTTIN,
    libc::SIGTTOU,
    libc::SIGPIPE,
];
/// How long a quiet pipe waits before the relay looks for its shell again.
const SHELL_CHECK_MILLISECONDS: libc::c_int = 1000;
const READ_SIZE: usize = 4096;

pub(crate) fn run_relay(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["pid"], &[], RELAY)?;
    let shell = options.int32("pid")?.filter(|pid| *pid > 0);
    for signal in IGNORED_SIGNALS {
        // SAFETY: SIG_IGN installs no handler, so nothing runs in signal context.
        unsafe { libc::signal(signal, libc::SIG_IGN) };
    }
    relay(shell, environment);
    Ok(0)
}

/// Ends at EOF or once the shell has gone, as a child it started may hold the
/// pipe open past it. Swift woke on the exit itself; a poll keeps one path.
fn relay(shell: Option<i32>, environment: &Environment) {
    // Unbuffered, as `poll` sees only the pipe: a line left in `Stdin`'s buffer waits for more.
    let Ok(input) = io::stdin().as_fd().try_clone_to_owned() else {
        return;
    };
    let mut input = File::from(input);
    let descriptor = input.as_raw_fd();
    let mut pending = Vec::new();
    let mut chunk = [0; READ_SIZE];
    loop {
        if let Some(pid) = shell
            && !has_input_while_alive(descriptor, pid)
        {
            set_non_blocking(descriptor);
            while let Ok(count @ 1..) = input.read(&mut chunk) {
                pending.extend_from_slice(&chunk[..count]);
                relay_lines(&mut pending, environment);
            }
            return;
        }
        match input.read(&mut chunk) {
            Ok(0) => return,
            Ok(count) => pending.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
        relay_lines(&mut pending, environment);
    }
}

/// True once the pipe is readable, EOF included; false once `pid` has gone.
fn has_input_while_alive(descriptor: libc::c_int, pid: i32) -> bool {
    loop {
        let mut watched = libc::pollfd {
            fd: descriptor,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one live pollfd, and its count says one.
        let ready = unsafe { libc::poll(&mut watched, 1, SHELL_CHECK_MILLISECONDS) };
        if ready > 0 {
            return true;
        }
        if !is_running(pid) {
            return false;
        }
    }
}

fn is_running(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    let result = unsafe { libc::kill(pid, 0) };
    result == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn set_non_blocking(descriptor: libc::c_int) {
    // SAFETY: fcntl on our own standard input, with flags it just returned.
    unsafe {
        let flags = libc::fcntl(descriptor, libc::F_GETFL);
        libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

fn relay_lines(pending: &mut Vec<u8>, environment: &Environment) {
    while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
        let line: Vec<u8> = pending.drain(..=end).collect();
        relay_line(&String::from_utf8_lossy(&line[..end]), environment);
    }
}

/// `kind first second`, as bash writes it; anything else is dropped, since
/// a child of the shell could write to the pipe too.
fn relay_line(line: &str, environment: &Environment) {
    let fields: Vec<&str> = line.split(' ').collect();
    let [kind, first, second] = fields.as_slice() else {
        return;
    };
    match *kind {
        COMMAND_STARTED => report_command_started(first.parse().ok(), Some(second), environment),
        COMMAND_FINISHED => {
            report_command_finished(first.parse().ok(), second.parse().ok(), environment);
        }
        _ => {}
    }
}
