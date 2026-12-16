//! What the kernel's table says of the processes around a hook: who ran the
//! helper, and the shells an agent left running at its Stop.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "macos")]
use macos as sys;

/// Past this many shells the walk gives up and names where it got to.
const MOST_SHELL_LAYERS: usize = 16;
/// Shells an agent might run a hook through. `login` is what a terminal puts
/// above the shell it starts.
const SHELLS: [&str; 10] = [
    "sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "login",
];

/// One process as the table holds it, cut to what the walks read.
struct ProcessRecord {
    parent: i32,
    /// The executable's name, cut to 15 bytes on Linux: enough to tell a
    /// shell from an agent.
    name: String,
}

/// The nearest ancestor of `start` that is not a shell, the agent past its `sh -c`
/// layers; at `boundary`, the app's pid, the topmost shell or its `login` instead.
pub fn reporting_pid(start: i32, boundary: Option<i32>) -> i32 {
    let mut current = start;
    for _ in 0..MOST_SHELL_LAYERS {
        let Some(process) = record(current) else {
            return current;
        };
        let is_shell = SHELLS.contains(&process.name.as_str());
        if !is_shell || process.parent <= 1 || Some(process.parent) == boundary {
            return current;
        }
        current = process.parent;
    }
    current
}

/// The process's children whose command line holds `marker`, which is how an
/// agent's own shells are told from its MCP servers.
pub(crate) fn children_whose_arguments_contain(pid: i32, marker: &str) -> Vec<i32> {
    if pid <= 0 {
        return Vec::new();
    }
    sys::children(pid)
        .into_iter()
        .filter(|&child| {
            process_arguments(child).is_some_and(|words| words.join(" ").contains(marker))
        })
        .collect()
}

/// The words a process was started with, `None` where they are not ours to read.
pub(crate) fn process_arguments(pid: i32) -> Option<Vec<String>> {
    sys::arguments(pid)
}

fn record(pid: i32) -> Option<ProcessRecord> {
    if pid <= 0 {
        return None;
    }
    sys::record(pid)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use multishell_test_support::dead_pid::dead_pid;
    use multishell_test_support::wait::poll_until;
    use multishell_test_support::waiting_shell::WaitingShell;

    use super::*;

    fn own_pid() -> i32 {
        std::process::id() as i32
    }

    #[test]
    fn a_process_that_is_not_a_shell_is_its_own_reporting_process() {
        assert_eq!(reporting_pid(own_pid(), None), own_pid());
    }

    #[test]
    fn the_walk_stops_short_of_the_app_and_names_the_shell_under_it() {
        let shell = WaitingShell::new().unwrap();

        assert_eq!(reporting_pid(shell.pid(), None), own_pid());
        assert_eq!(reporting_pid(shell.pid(), Some(own_pid())), shell.pid());
    }

    #[test]
    fn children_are_found_by_a_word_of_their_command_line() {
        let marked = WaitingShell::marked("/gemini-shell-test/bgpids.tmp").unwrap();
        let plain = WaitingShell::new().unwrap();
        let found = || children_whose_arguments_contain(own_pid(), "/gemini-shell-");

        assert!(poll_until(Duration::from_secs(8), || found().contains(&marked.pid())));
        assert!(!found().contains(&plain.pid()));
        assert!(children_whose_arguments_contain(dead_pid(), "x").is_empty());
    }
}
