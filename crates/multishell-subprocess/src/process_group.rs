//! Signals to a program and all it started, which share a process group.

use std::time::Duration;

use rustix::process::{Pid, Signal};

/// A program that ignores its hang-up is killed after this.
pub const KILL_AFTER_HANG_UP: Duration = Duration::from_secs(3);

/// `None` for zero and below, which name process groups rather than a process.
pub(crate) fn process_id(pid: i32) -> Option<Pid> {
    if pid <= 0 {
        return None;
    }
    Pid::from_raw(pid)
}

/// Whether some process has this id now, this account's or another's.
pub fn is_pid_in_use(pid: i32) -> bool {
    let Some(pid) = process_id(pid) else {
        return false;
    };
    matches!(
        rustix::process::test_kill_process(pid),
        Ok(()) | Err(rustix::io::Errno::PERM)
    )
}

/// As closing a terminal window does, to the group the program leads.
pub fn hang_up_group(pid: i32) {
    signal_group(pid, Signal::HUP);
}

/// For a group that outlives its hang-up.
pub fn kill_group(pid: i32) {
    signal_group(pid, Signal::KILL);
}

/// The group's leader is our unreaped child, so the id cannot have been reused.
fn signal_group(pid: i32, signal: Signal) {
    if let Some(group) = process_id(pid) {
        let _gone = rustix::process::kill_process_group(group, signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pid_of_zero_or_below_names_no_running_process() {
        for pid in [0, -1, -2] {
            assert!(!is_pid_in_use(pid), "pid {pid}");
        }
    }
}
