//! What this process and everything under it hold and spend, read for the
//! debug tools. See Docs/design/debug-tools.md for what each figure takes in.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::agent_hooks::process_arguments;

#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "linux")]
pub(crate) use linux::ProcessStat;
#[cfg(target_os = "macos")]
use macos as sys;

/// Run by these, a process is known by its script: every Node agent is `node`.
/// A framework Python, Homebrew's and Apple's, runs as `Python`.
const INTERPRETERS: [&str; 8] = [
    "bun", "deno", "node", "perl", "python", "Python", "python3", "ruby",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessUsage {
    pub pid: i32,
    pub parent: i32,
    /// An interpreter is named with its script, as `node gemini`.
    pub name: String,
    pub footprint: u64,
    pub cpu_time: Duration,
}

/// One child of this process and everything under it: a pane's shell and what
/// it runs, or a command started here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessTree {
    pub root: i32,
    /// Those readable, which another user's are not.
    pub processes: Vec<ProcessUsage>,
}

/// One thread of this process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadUsage {
    pub id: u64,
    /// Empty where the thread was never named; Linux keeps 15 bytes of it.
    pub name: String,
    pub is_main: bool,
    pub cpu_time: Duration,
}

/// Counted since this process started; `None` where the system keeps no count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessActivity {
    pub disk_bytes_read: Option<u64>,
    pub disk_bytes_written: Option<u64>,
    /// Wakeups from an interrupt or a timer.
    pub interrupt_wakeups: Option<u64>,
    /// Those of the interrupt wakeups that brought the whole processor out of idle.
    pub package_idle_wakeups: Option<u64>,
    pub peak_footprint: Option<u64>,
}

/// What this process's footprint is made of, `None` where the system does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FootprintParts {
    /// The mapped graphics memory; what is not mapped in no safe call reports.
    pub gpu: Option<u64>,
    /// What the allocator holds, freed blocks included.
    pub heap: Option<u64>,
}

/// How hard the whole system is pressed for memory, mildest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemoryPressure {
    Normal,
    Warning,
    Critical,
}

/// One look at this process and everything under it.
#[derive(Clone, Debug)]
pub struct ResourceReading {
    pub own: Option<ProcessUsage>,
    pub activity: ProcessActivity,
    pub parts: FootprintParts,
    /// Empty where the read failed.
    pub threads: Vec<ThreadUsage>,
    pub open_file_count: Option<usize>,
    pub memory_pressure: Option<MemoryPressure>,
    pub trees: Vec<ProcessTree>,
    /// When the CPU times were read, which a slow read after them leaves alone.
    pub cpu_read_at: Instant,
}

/// What a program used over its whole life, the ones it ran left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitUsage {
    pub pid: i32,
    pub cpu_time: Duration,
    /// `None` on Linux, which drops it as the program exits.
    pub peak_footprint: Option<u64>,
}

/// Of a child that has exited and is not reaped yet.
pub(crate) fn exit_usage(pid: i32) -> Option<ExitUsage> {
    sys::exit_usage(pid)
}

/// Takes milliseconds, so off the main thread.
pub fn read_own_resources() -> ResourceReading {
    let own_pid = std::process::id() as i32;
    let table = sys::ProcessTable::read();
    let trees = child_trees(own_pid, &table);
    let own = table.usage(own_pid, std::os::unix::process::parent_id() as i32);
    let threads = sys::threads();
    let cpu_read_at = Instant::now();
    ResourceReading {
        own,
        activity: sys::activity(),
        parts: sys::footprint_parts(),
        threads,
        open_file_count: sys::open_file_count(),
        memory_pressure: sys::memory_pressure(),
        trees,
        cpu_read_at,
    }
}

fn child_trees(pid: i32, table: &sys::ProcessTable) -> Vec<ProcessTree> {
    table
        .children(pid)
        .into_iter()
        .map(|root| ProcessTree {
            root,
            processes: processes_from(root, pid, table),
        })
        .collect()
}

/// Each with the parent the walk found it under.
fn processes_from(root: i32, parent: i32, table: &sys::ProcessTable) -> Vec<ProcessUsage> {
    let mut found = Vec::new();
    let mut visited = HashSet::new();
    let mut pending = vec![(root, parent)];
    while let Some((pid, parent)) = pending.pop() {
        if !visited.insert(pid) {
            continue;
        }
        found.extend(table.usage(pid, parent).map(named_by_script));
        pending.extend(table.children(pid).into_iter().map(|child| (child, pid)));
    }
    found
}

fn named_by_script(usage: ProcessUsage) -> ProcessUsage {
    if !INTERPRETERS.contains(&usage.name.as_str()) {
        return usage;
    }
    let arguments = process_arguments(usage.pid).unwrap_or_default();
    ProcessUsage {
        name: interpreter_label(&usage.name, &arguments),
        ..usage
    }
}

fn interpreter_label(name: &str, arguments: &[String]) -> String {
    arguments
        .iter()
        .skip(1)
        .find(|argument| !argument.starts_with('-'))
        .and_then(|script| Path::new(script).file_name())
        .map_or_else(
            || name.to_owned(),
            |script| format!("{name} {}", script.to_string_lossy()),
        )
}

#[cfg(test)]
mod tests {
    use multishell_test_support::waiting_shell::WaitingShell;

    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn an_interpreter_is_named_with_its_script_past_its_own_options() {
        let label = |line: &str| interpreter_label("node", &words(line));

        assert_eq!(
            label("node --no-warnings /opt/bin/gemini -p"),
            "node gemini"
        );
        assert_eq!(label("node"), "node");
        assert_eq!(label("node -i"), "node");
    }

    #[test]
    fn a_child_is_found_under_this_process_with_what_it_holds() {
        let shell = WaitingShell::new().unwrap();

        let reading = read_own_resources();

        let tree = reading
            .trees
            .iter()
            .find(|tree| tree.root == shell.pid())
            .unwrap();
        let root = &tree.processes[0];
        assert_eq!(root.pid, shell.pid());
        assert_eq!(root.parent, std::process::id() as i32);
        assert!(root.footprint > 0);
        assert!(!root.name.is_empty());
    }

    #[test]
    fn this_process_is_read_with_its_threads_files_and_disk() {
        let reading = read_own_resources();

        let own = reading.own.unwrap();
        assert_eq!(own.pid, std::process::id() as i32);
        assert!(own.footprint > 0);
        assert!(reading.activity.peak_footprint.unwrap() >= own.footprint / 2);
        assert!(reading.activity.disk_bytes_read.is_some());
        assert!(reading.open_file_count.unwrap() >= 3);
        assert_eq!(
            reading
                .threads
                .iter()
                .filter(|thread| thread.is_main)
                .count(),
            1
        );
    }

    #[test]
    fn a_named_threads_cpu_time_is_read_in_the_units_the_clock_runs_in() {
        let busy_for = Duration::from_millis(300);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let (finished, spun) = std::sync::mpsc::channel();
        let busy = std::thread::Builder::new()
            .name("busy-for-test".to_owned())
            .spawn(move || {
                let started = Instant::now();
                while started.elapsed() < busy_for {
                    std::hint::black_box(0);
                }
                finished.send(()).unwrap();
                let _released = held.recv();
            })
            .unwrap();
        spun.recv().unwrap();

        let reading = read_own_resources();
        drop(release);
        busy.join().unwrap();

        let thread = reading
            .threads
            .iter()
            .find(|thread| thread.name == "busy-for-test")
            .unwrap();
        assert!(thread.cpu_time > Duration::from_millis(30), "{thread:?}");
        assert!(thread.cpu_time <= busy_for * 2, "{thread:?}");
        let own = reading.own.unwrap();
        assert!(own.cpu_time >= thread.cpu_time / 2, "{own:?} {thread:?}");
        assert!(own.cpu_time < Duration::from_secs(3_600), "{own:?}");
    }
}
