//! `relay`: one per bash shell, reporting each command its hooks write down a
//! pipe, so a command costs no helper launch.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsFd, BorrowedFd};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::process::Pid;

use crate::Environment;
use crate::command_options::CommandOptions;
use crate::reports::{
    COMMAND_FINISHED, COMMAND_STARTED, report_command_finished, report_command_started,
};
use crate::usage_error::Outcome;

pub(crate) const RELAY: &str = "relay";
/// It shares the shell's process group, so Ctrl-C, Ctrl-Z and the hang-up before
/// the last lines reach it too. Each is caught and dropped: no safe call ignores one.
const UNHEEDED_SIGNALS: [i32; 7] = [
    signal_hook::consts::SIGHUP,
    signal_hook::consts::SIGINT,
    signal_hook::consts::SIGQUIT,
    signal_hook::consts::SIGTSTP,
    signal_hook::consts::SIGTTIN,
    signal_hook::consts::SIGTTOU,
    signal_hook::consts::SIGPIPE,
];
/// How long a quiet pipe waits before the relay looks for its shell again.
const SHELL_CHECK_INTERVAL: Timespec = Timespec {
    tv_sec: 1,
    tv_nsec: 0,
};
const READ_SIZE: usize = 4096;

pub(crate) fn run_relay(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["pid"], &[], RELAY)?;
    let shell = options.int32("pid")?.filter(|pid| *pid > 0);
    let heard = Arc::new(AtomicBool::new(false));
    for signal in UNHEEDED_SIGNALS {
        let _unregistrable = signal_hook::flag::register(signal, Arc::clone(&heard));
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
    let mut pending = Vec::new();
    let mut chunk = [0; READ_SIZE];
    loop {
        if let Some(pid) = shell
            && !has_input_while_alive(input.as_fd(), pid)
        {
            let _unchanged = rustix::io::ioctl_fionbio(&input, true);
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
fn has_input_while_alive(input: BorrowedFd<'_>, pid: i32) -> bool {
    loop {
        let mut watched = [PollFd::from_borrowed_fd(input, PollFlags::IN)];
        if rustix::event::poll(&mut watched, Some(&SHELL_CHECK_INTERVAL))
            .is_ok_and(|ready| ready > 0)
        {
            return true;
        }
        if !is_running(pid) {
            return false;
        }
    }
}

fn is_running(pid: i32) -> bool {
    let Some(pid) = Pid::from_raw(pid) else {
        return false;
    };
    matches!(
        rustix::process::test_kill_process(pid),
        Ok(()) | Err(rustix::io::Errno::PERM)
    )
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
