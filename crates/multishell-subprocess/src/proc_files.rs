//! What Linux says of a process in `/proc/<pid>/stat` and `status`.

use std::fs;
use std::path::Path;
use std::time::Duration;

const BYTES_PER_KIBIBYTE: u64 = 1024;

/// Decoded lossily, as the kernel can cut a process's name inside a character.
pub fn read_text(path: impl AsRef<Path>) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// What a folder names by number, such as `/proc` its processes.
#[cfg(target_os = "linux")]
pub fn numbered_entries(folder: &Path) -> Vec<i32> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

/// A `/proc/<pid>/stat` line, or a thread's, cut to what is read of it.
pub struct ProcessStat {
    /// Cut to 15 bytes by the kernel.
    pub name: String,
    pub parent: i32,
    pub cpu_time: Duration,
}

impl ProcessStat {
    pub fn read(path: impl AsRef<Path>) -> Option<ProcessStat> {
        ProcessStat::parse(&read_text(path)?)
    }

    /// The name sits in parentheses and may hold either, so the fields start
    /// after the last `)`: state, parent, then user and system time 12th and 13th.
    fn parse(line: &str) -> Option<ProcessStat> {
        let open = line.find('(')?;
        let close = line.rfind(')')?;
        let name = line.get(open + 1..close)?.to_owned();
        let fields: Vec<&str> = line.get(close + 1..)?.split_whitespace().collect();
        let ticks = |index: usize| fields.get(index)?.parse::<u64>().ok();
        Some(ProcessStat {
            name,
            parent: fields.get(1)?.parse().ok()?,
            cpu_time: clock_ticks(ticks(11)? + ticks(12)?),
        })
    }
}

fn clock_ticks(ticks: u64) -> Duration {
    let per_second = rustix::param::clock_ticks_per_second().max(1);
    Duration::from_nanos(ticks.saturating_mul(1_000_000_000 / per_second))
}

pub fn status_bytes(status: &str, field: &str) -> Option<u64> {
    let kibibytes = value_of(status, field)?.split_whitespace().next()?;
    Some(kibibytes.parse::<u64>().ok()? * BYTES_PER_KIBIBYTE)
}

/// Signal 1 is the lowest bit. `None` where `/proc` is not there to read.
#[cfg(target_os = "linux")]
pub(crate) fn own_ignored_signals() -> Option<u64> {
    ignored_signals(&read_text("/proc/self/status")?)
}

fn ignored_signals(status: &str) -> Option<u64> {
    u64::from_str_radix(value_of(status, "SigIgn")?, 16).ok()
}

pub fn value_of<'a>(text: &'a str, field: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))
        .map(str::trim)
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_name_cut_inside_a_character_loses_that_character_and_no_figure() {
        let cut_name = &"разработка".as_bytes()[..15];
        let folder = scratch_dir("proc-files");
        let (stat, status) = (folder.path().join("stat"), folder.path().join("status"));
        let fields = b") S 7 42 42 0 42 0 1 2 3 4 150 60 0 0 20 0 1 0 999 0 0\n";
        fs::write(&stat, [b"42 (", cut_name, fields].concat()).unwrap();
        let figures = b"\nUmask:\t0022\nVmHWM:\t    2048 kB\n";
        fs::write(&status, [b"Name:\t", cut_name, figures].concat()).unwrap();

        let read = ProcessStat::read(&stat).unwrap();
        let peak = status_bytes(&read_text(&status).unwrap(), "VmHWM");

        assert_eq!(read.name, "разрабо\u{fffd}");
        assert_eq!((read.parent, read.cpu_time), (7, clock_ticks(210)));
        assert_eq!(peak, Some(2 << 20));
    }

    #[test]
    fn the_signals_a_process_ignores_are_read_by_their_bits() {
        let status = "Name:\tdaemon\nSigBlk:\t0000000000000000\nSigIgn:\t0000000000001007\n";
        assert_eq!(ignored_signals(status), Some(0b1_0000_0000_0111));
        assert_eq!(ignored_signals("Name:\tdaemon\n"), None);
    }

    #[test]
    fn a_name_holding_parentheses_and_spaces_leaves_the_parent_and_times_in_place() {
        let line = "42 (a (b) c) S 7 42 42 34816 42 4194560 1 2 3 4 150 60 0 0 20 0 1 0 999 0 0";
        let stat = ProcessStat::parse(line).unwrap();
        assert_eq!(stat.name, "a (b) c");
        assert_eq!(stat.parent, 7);
        assert_eq!(stat.cpu_time, clock_ticks(210));
    }
}
