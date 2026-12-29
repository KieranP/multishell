//! What the macOS kernel says by name, and the CPU time it counts in ticks of its own.

use std::ops::Range;
use std::sync::LazyLock;
use std::time::Duration;

use sysctl::{Ctl, CtlType, CtlValue, Sysctl};

const NANOSECONDS_PER_SECOND: u128 = 1_000_000_000;

/// `proc_pid_rusage` counts CPU time in these, not the nanoseconds its header
/// says: 125/3 ns each on Apple silicon.
static TICKS_PER_SECOND: LazyLock<Option<u64>> =
    LazyLock::new(|| match kernel_value("hw.tbfrequency")? {
        CtlValue::S64(ticks) => u64::try_from(ticks).ok().filter(|&ticks| ticks > 0),
        CtlValue::U64(ticks) => Some(ticks).filter(|&ticks| ticks > 0),
        _ => None,
    });

pub fn kernel_value(name: &str) -> Option<CtlValue> {
    Ctl::new(name).ok()?.value().ok()
}

/// `struct kinfo_proc`, the same on both of a Mac's processors.
const PROCESS_ENTRY_LENGTH: usize = 648;
/// Where `kp_proc.p_pid` and `kp_proc.p_sigignore` are in one.
const PROCESS_ID: Range<usize> = 40..44;
const IGNORED_SIGNALS: Range<usize> = 232..236;

/// The table is sized and then read, so a process started between the two fails the read: one in
/// eight did with processes coming and going throughout.
const TABLE_READS: usize = 20;

/// Signal 1 is the lowest bit. Found in the whole table, 0.4 MB, as the kernel
/// has no name for one process's entry and the call that takes its pid is `unsafe`.
pub(crate) fn own_ignored_signals() -> Option<u64> {
    let table = Ctl::new_with_type("kern.proc.all", CtlType::Struct, "").ok()?;
    let CtlValue::Struct(table) = (0..TABLE_READS).find_map(|_| table.value().ok())? else {
        return None;
    };
    let (entries, _) = table.as_chunks::<PROCESS_ENTRY_LENGTH>();
    let field = |entry: &[u8], place: Range<usize>| {
        Some(u32::from_ne_bytes(entry.get(place)?.try_into().ok()?))
    };
    let is_own =
        |entry: &&[u8; PROCESS_ENTRY_LENGTH]| field(*entry, PROCESS_ID) == Some(std::process::id());
    field(entries.iter().find(is_own)?, IGNORED_SIGNALS).map(u64::from)
}

pub fn cpu_time(user_ticks: u64, system_ticks: u64) -> Option<Duration> {
    let ticks = u128::from(user_ticks) + u128::from(system_ticks);
    let nanoseconds = ticks * NANOSECONDS_PER_SECOND / u128::from((*TICKS_PER_SECOND)?);
    Some(Duration::from_nanos(u64::try_from(nanoseconds).ok()?))
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::*;

    fn start_and_end_programs_until(has_ended: &AtomicBool) {
        while !has_ended.load(Ordering::Relaxed) {
            let programs: Vec<_> = (0..12)
                .filter_map(|_| Command::new("/usr/bin/true").spawn().ok())
                .collect();
            for mut program in programs {
                program.wait().unwrap();
            }
        }
    }

    #[test]
    fn the_ignored_signals_are_read_while_other_processes_come_and_go() {
        let has_ended = AtomicBool::new(false);
        let missed = std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| start_and_end_programs_until(&has_ended));
            }
            let end = Instant::now() + Duration::from_secs(1);
            let mut missed = 0;
            while Instant::now() < end {
                missed += usize::from(own_ignored_signals().is_none());
            }
            has_ended.store(true, Ordering::Relaxed);
            missed
        });
        assert_eq!(missed, 0);
    }
}
