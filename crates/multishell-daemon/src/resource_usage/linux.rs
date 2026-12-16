use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use tokio::time::Instant;

use super::{
    ExitUsage, FootprintParts, MemoryPressure, ProcessActivity, ProcessUsage, ThreadUsage,
};

const BYTES_PER_KIBIBYTE: u64 = 1024;
/// tokio's timer is no finer.
const SHORTEST_BETWEEN_LOOKS: Duration = Duration::from_millis(1);
const LONGEST_BETWEEN_LOOKS: Duration = Duration::from_millis(50);
const LOOKS_PER_RUN_SO_FAR: u32 = 16;
/// Shares of the last ten seconds lost waiting on memory: by some task, which
/// warns, and by every task at once.
const WARNING_SOME_PERCENT: f64 = 7.0;
const CRITICAL_FULL_PERCENT: f64 = 10.0;

/// A `/proc/<pid>/stat` line, or a thread's, cut to what is read of it.
pub(crate) struct ProcessStat {
    /// Cut to 15 bytes by the kernel.
    pub(crate) name: String,
    pub(crate) parent: i32,
    cpu_time: Duration,
}

impl ProcessStat {
    pub(crate) fn read(path: impl AsRef<Path>) -> Option<ProcessStat> {
        ProcessStat::parse(&fs::read_to_string(path).ok()?)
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

/// Every process read once, as `/proc` lists children only by scanning it.
pub(super) struct ProcessTable {
    stats: HashMap<i32, ProcessStat>,
    children: HashMap<i32, Vec<i32>>,
}

impl ProcessTable {
    pub(super) fn read() -> ProcessTable {
        let stats: HashMap<i32, ProcessStat> = numbered_entries(Path::new("/proc"))
            .into_iter()
            .filter_map(|pid| Some((pid, ProcessStat::read(format!("/proc/{pid}/stat"))?)))
            .collect();
        let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
        for (&pid, stat) in &stats {
            children.entry(stat.parent).or_default().push(pid);
        }
        ProcessTable { stats, children }
    }

    pub(super) fn children(&self, pid: i32) -> Vec<i32> {
        self.children.get(&pid).cloned().unwrap_or_default()
    }

    pub(super) fn usage(&self, pid: i32, parent: i32) -> Option<ProcessUsage> {
        let stat = self.stats.get(&pid)?;
        let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        Some(ProcessUsage {
            pid,
            parent,
            name: stat.name.clone(),
            footprint: footprint(&status)?,
            cpu_time: stat.cpu_time,
        })
    }
}

/// The peak is read while the program runs. `wait4` has one after the exit, but
/// it is this process's own size where that is larger. Docs/design/debug-tools.md.
pub(crate) struct ExitWatch {
    pid: i32,
    started_at: Instant,
    next_look: Instant,
    peak: Option<u64>,
}

impl ExitWatch {
    pub(crate) fn new(pid: i32) -> ExitWatch {
        let started_at = Instant::now();
        ExitWatch {
            pid,
            started_at,
            next_look: started_at + SHORTEST_BETWEEN_LOOKS,
            peak: None,
        }
    }

    /// Less often the longer it runs, so the last is never far from the end.
    pub(crate) async fn look_while_it_runs(&mut self) {
        tokio::time::sleep_until(self.next_look).await;
        let status = fs::read_to_string(format!("/proc/{}/status", self.pid));
        if let Some(peak) = status
            .ok()
            .and_then(|status| status_bytes(&status, "VmHWM"))
        {
            self.peak = Some(peak);
        }
        let between_looks = self.started_at.elapsed() / LOOKS_PER_RUN_SO_FAR;
        self.next_look =
            Instant::now() + between_looks.clamp(SHORTEST_BETWEEN_LOOKS, LONGEST_BETWEEN_LOOKS);
    }

    /// Of a child that has exited and is not reaped yet.
    pub(crate) fn usage(&self) -> Option<ExitUsage> {
        Some(ExitUsage {
            pid: self.pid,
            cpu_time: ProcessStat::read(format!("/proc/{}/stat", self.pid))?.cpu_time,
            peak_footprint: self.peak,
        })
    }
}

fn numbered_entries(folder: &Path) -> Vec<i32> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

/// The pages no file could give back, swapped ones included, which is the
/// nearest to macOS's footprint. `None` for a zombie, which has none.
fn footprint(status: &str) -> Option<u64> {
    let private = status_bytes(status, "RssAnon")?;
    let shared = status_bytes(status, "RssShmem").unwrap_or(0);
    let swapped = status_bytes(status, "VmSwap").unwrap_or(0);
    Some(private + shared + swapped)
}

fn status_bytes(status: &str, field: &str) -> Option<u64> {
    let kibibytes = value_of(status, field)?.split_whitespace().next()?;
    Some(kibibytes.parse::<u64>().ok()? * BYTES_PER_KIBIBYTE)
}

fn value_of<'a>(text: &'a str, field: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))
        .map(str::trim)
}

pub(super) fn threads() -> Vec<ThreadUsage> {
    let own_pid = std::process::id() as i32;
    numbered_entries(Path::new("/proc/self/task"))
        .into_iter()
        .filter_map(|id| {
            let stat = ProcessStat::read(format!("/proc/self/task/{id}/stat"))?;
            Some(ThreadUsage {
                id: u64::try_from(id).ok()?,
                name: stat.name,
                is_main: id == own_pid,
                cpu_time: stat.cpu_time,
            })
        })
        .collect()
}

/// No wakeups, which Linux counts for no process. The peak is the largest
/// resident size, mapped files included: the one lifetime peak it keeps.
pub(super) fn activity() -> ProcessActivity {
    let disk = fs::read_to_string("/proc/self/io").unwrap_or_default();
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    ProcessActivity {
        disk_bytes_read: value_of(&disk, "read_bytes").and_then(|count| count.parse().ok()),
        disk_bytes_written: value_of(&disk, "write_bytes").and_then(|count| count.parse().ok()),
        interrupt_wakeups: None,
        package_idle_wakeups: None,
        peak_footprint: status_bytes(&status, "VmHWM"),
    }
}

/// Less the one the count itself opens.
pub(super) fn open_file_count() -> Option<usize> {
    fs::read_dir("/proc/self/fd").ok()?.count().checked_sub(1)
}

/// `/proc` tells neither the allocator's pages from any other private ones nor
/// what the GPU holds.
pub(super) fn footprint_parts() -> FootprintParts {
    FootprintParts::default()
}

/// `None` where the kernel was built or booted without pressure stalls.
pub(super) fn memory_pressure() -> Option<MemoryPressure> {
    pressure_level(&fs::read_to_string("/proc/pressure/memory").ok()?)
}

fn pressure_level(stalls: &str) -> Option<MemoryPressure> {
    let share = |kind: &str| {
        stalls
            .lines()
            .find_map(|line| line.strip_prefix(kind)?.trim_start().strip_prefix("avg10="))?
            .split_whitespace()
            .next()?
            .parse::<f64>()
            .ok()
    };
    let some = share("some")?;
    if share("full").is_some_and(|full| full >= CRITICAL_FULL_PERCENT) {
        Some(MemoryPressure::Critical)
    } else if some >= WARNING_SOME_PERCENT {
        Some(MemoryPressure::Warning)
    } else {
        Some(MemoryPressure::Normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_holding_parentheses_and_spaces_leaves_the_parent_and_times_in_place() {
        let line = "42 (a (b) c) S 7 42 42 34816 42 4194560 1 2 3 4 150 60 0 0 20 0 1 0 999 0 0";
        let stat = ProcessStat::parse(line).unwrap();
        assert_eq!(stat.name, "a (b) c");
        assert_eq!(stat.parent, 7);
        assert_eq!(stat.cpu_time, clock_ticks(210));
    }

    #[test]
    fn the_footprint_adds_private_shared_and_swapped_pages_and_no_files() {
        let status = "Name:\tsh\nVmHWM:\t    9000 kB\nRssAnon:\t     100 kB\n\
                      RssFile:\t    5000 kB\nRssShmem:\t      20 kB\nVmSwap:\t       3 kB\n";
        assert_eq!(footprint(status), Some(123 * 1024));
        assert_eq!(footprint("Name:\tzombie\n"), None);
    }

    #[tokio::test]
    async fn a_programs_peak_is_the_most_it_held_and_none_before_the_first_look() {
        let script = "held=$(head -c 30000000 /dev/zero | tr '\\0' a); held=; sleep 30; :";
        let mut child = tokio::process::Command::new("/bin/bash")
            .args(["-c", script])
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut watch = ExitWatch::new(i32::try_from(child.id().unwrap()).unwrap());
        assert_eq!(watch.usage().unwrap().peak_footprint, None);

        let looking = async {
            while watch.peak.is_none_or(|peak| peak < 30_000_000) {
                watch.look_while_it_runs().await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), looking)
            .await
            .unwrap();

        child.kill().await.unwrap();
        watch.next_look = Instant::now();
        watch.look_while_it_runs().await;
        assert!(watch.peak.unwrap() >= 30_000_000);
    }

    #[test]
    fn pressure_is_read_from_the_last_ten_seconds_stalls() {
        let level = |some: &str, full: &str| {
            pressure_level(&format!(
                "some avg10={some} avg60=0.00 avg300=0.00 total=1\n\
                 full avg10={full} avg60=0.00 avg300=0.00 total=1\n"
            ))
        };
        assert_eq!(level("0.00", "0.00"), Some(MemoryPressure::Normal));
        assert_eq!(level("7.50", "2.00"), Some(MemoryPressure::Warning));
        assert_eq!(level("40.00", "12.00"), Some(MemoryPressure::Critical));
        assert_eq!(pressure_level(""), None);
    }
}
