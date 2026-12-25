use std::collections::HashMap;
use std::fs;
use std::path::Path;

use multishell_subprocess::proc_files::{
    ProcessStat, numbered_entries, read_text, status_bytes, value_of,
};

use super::{FootprintParts, MemoryPressure, ProcessActivity, ProcessUsage, ThreadUsage};

/// Shares of the last ten seconds lost waiting on memory: by some task, which
/// warns, and by every task at once.
const WARNING_SOME_PERCENT: f64 = 7.0;
const CRITICAL_FULL_PERCENT: f64 = 10.0;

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
        let status = read_text(format!("/proc/{pid}/status"))?;
        Some(ProcessUsage {
            pid,
            parent,
            name: stat.name.clone(),
            footprint: footprint(&status)?,
            cpu_time: stat.cpu_time,
        })
    }
}

/// The pages no file could give back, swapped ones included, which is the
/// nearest to macOS's footprint. `None` for a zombie, which has none.
fn footprint(status: &str) -> Option<u64> {
    let private = status_bytes(status, "RssAnon")?;
    let shared = status_bytes(status, "RssShmem").unwrap_or(0);
    let swapped = status_bytes(status, "VmSwap").unwrap_or(0);
    Some(private + shared + swapped)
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
    fn the_footprint_adds_private_shared_and_swapped_pages_and_no_files() {
        let status = "Name:\tsh\nVmHWM:\t    9000 kB\nRssAnon:\t     100 kB\n\
                      RssFile:\t    5000 kB\nRssShmem:\t      20 kB\nVmSwap:\t       3 kB\n";
        assert_eq!(footprint(status), Some(123 * 1024));
        assert_eq!(footprint("Name:\tzombie\n"), None);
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
