mod own_memory;

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

use libproc::bsd_info::BSDInfo;
use libproc::file_info::ListFDs;
use libproc::pid_rusage::{RUsageInfoV0, RUsageInfoV4, pidrusage};
use libproc::proc_pid::{self, ListThreads, PIDInfo, PidInfoFlavor, listpidinfo, pidinfo};
use libproc::processes::{ProcFilter, pids_by_type};
use libproc::thread_info::ThreadInfo;
use sysctl::{Ctl, CtlValue, Sysctl};

use super::{
    ExitUsage, FootprintParts, HeapMemory, MemoryPressure, ProcessActivity, ProcessUsage,
    ThreadUsage,
};

/// Room for what is opened between a count and the list it sizes.
const LIST_HEADROOM: usize = 16;
/// A list is cut, not grown, past this many threads.
const MOST_THREADS: usize = 1024;
/// What Rust names the thread `main` runs on, which libproc does not mark.
const MAIN_THREAD_NAME: &str = "main";
const NANOSECONDS_PER_SECOND: u128 = 1_000_000_000;

/// The memory tags malloc gives its pages, less the analysis tool's own.
const MALLOC_TAGS: [u32; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13];
const IOSURFACE_TAG: u32 = 88;
const IOACCELERATOR_TAG: u32 = 100;

/// `proc_pid_rusage` counts CPU time in these, not the nanoseconds its header
/// says: 125/3 ns each on Apple silicon.
static TICKS_PER_SECOND: LazyLock<Option<u64>> =
    LazyLock::new(|| match system_value("hw.tbfrequency")? {
        CtlValue::S64(ticks) => u64::try_from(ticks).ok().filter(|&ticks| ticks > 0),
        CtlValue::U64(ticks) => Some(ticks).filter(|&ticks| ticks > 0),
        _ => None,
    });

fn system_value(name: &str) -> Option<CtlValue> {
    Ctl::new(name).ok()?.value().ok()
}

fn cpu_time(user_ticks: u64, system_ticks: u64) -> Option<Duration> {
    let ticks = u128::from(user_ticks) + u128::from(system_ticks);
    let nanoseconds = ticks * NANOSECONDS_PER_SECOND / u128::from((*TICKS_PER_SECOND)?);
    Some(Duration::from_nanos(u64::try_from(nanoseconds).ok()?))
}

/// The kernel lists a process's children itself, 8 µs a list, so nothing is
/// read ahead.
pub(super) struct ProcessTable;

impl ProcessTable {
    pub(super) fn read() -> ProcessTable {
        ProcessTable
    }

    pub(super) fn children(&self, pid: i32) -> Vec<i32> {
        let Ok(parent) = u32::try_from(pid) else {
            return Vec::new();
        };
        // No child at all comes back as an error.
        pids_by_type(ProcFilter::ByParentProcess { ppid: parent })
            .unwrap_or_default()
            .into_iter()
            .filter_map(|child| i32::try_from(child).ok())
            .collect()
    }

    pub(super) fn usage(&self, pid: i32, parent: i32) -> Option<ProcessUsage> {
        let usage: RUsageInfoV0 = pidrusage(pid).ok()?;
        Some(ProcessUsage {
            pid,
            parent,
            name: proc_pid::name(pid).unwrap_or_else(|_| pid.to_string()),
            footprint: usage.ri_phys_footprint,
            cpu_time: cpu_time(usage.ri_user_time, usage.ri_system_time)?,
        })
    }
}

/// The kernel keeps all of it until the program is reaped.
pub(crate) struct ExitWatch {
    pid: i32,
}

impl ExitWatch {
    pub(crate) fn new(pid: i32) -> ExitWatch {
        ExitWatch { pid }
    }

    pub(crate) async fn look_while_it_runs(&mut self) {
        std::future::pending().await
    }

    /// Of a child that has exited and is not reaped yet.
    pub(crate) fn usage(&self) -> Option<ExitUsage> {
        let usage: RUsageInfoV4 = pidrusage(self.pid).ok()?;
        Some(ExitUsage {
            pid: self.pid,
            cpu_time: cpu_time(usage.ri_user_time, usage.ri_system_time)?,
            peak_footprint: Some(usage.ri_lifetime_max_phys_footprint),
        })
    }
}

fn own_pid() -> i32 {
    std::process::id() as i32
}

pub(super) fn threads() -> Vec<ThreadUsage> {
    let pid = own_pid();
    listpidinfo::<ListThreads>(pid, MOST_THREADS)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            let thread: ThreadInfo = pidinfo(pid, id).ok()?;
            let name = text(&thread.pth_name);
            Some(ThreadUsage {
                id,
                is_main: name == MAIN_THREAD_NAME,
                name,
                cpu_time: Duration::from_nanos(thread.pth_user_time + thread.pth_system_time),
            })
        })
        .collect()
}

fn text(characters: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = characters
        .iter()
        .map(|&character| character as u8)
        .take_while(|&byte| byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

pub(super) fn activity() -> ProcessActivity {
    let Ok(usage) = pidrusage::<RUsageInfoV4>(own_pid()) else {
        return ProcessActivity::default();
    };
    ProcessActivity {
        disk_bytes_read: Some(usage.ri_diskio_bytesread),
        disk_bytes_written: Some(usage.ri_diskio_byteswritten),
        interrupt_wakeups: Some(usage.ri_interrupt_wkups),
        package_idle_wakeups: Some(usage.ri_pkg_idle_wkups),
        peak_footprint: Some(usage.ri_lifetime_max_phys_footprint),
    }
}

pub(super) fn open_file_count() -> Option<usize> {
    let process: BSDInfo = pidinfo(own_pid(), 0).ok()?;
    let most = usize::try_from(process.pbi_nfiles).ok()? + LIST_HEADROOM;
    Some(listpidinfo::<ListFDs>(own_pid(), most).ok()?.len())
}

pub(super) fn memory_pressure() -> Option<MemoryPressure> {
    match system_value("kern.memorystatus_vm_pressure_level")? {
        CtlValue::Int(1) => Some(MemoryPressure::Normal),
        CtlValue::Int(2) => Some(MemoryPressure::Warning),
        CtlValue::Int(4) => Some(MemoryPressure::Critical),
        _ => None,
    }
}

/// `proc_regioninfo`, which libproc names a request for and no type.
#[repr(C)]
struct MemoryRegion {
    protection: u32,
    maximum_protection: u32,
    inheritance: u32,
    flags: u32,
    offset: u64,
    behavior: u32,
    user_wired_count: u32,
    user_tag: u32,
    pages_resident: u32,
    pages_shared_now_private: u32,
    pages_swapped_out: u32,
    pages_dirtied: u32,
    reference_count: u32,
    shadow_depth: u32,
    share_mode: u32,
    private_pages_resident: u32,
    shared_pages_resident: u32,
    object_id: u32,
    depth: u32,
    address: u64,
    size: u64,
}

impl PIDInfo for MemoryRegion {
    fn flavor() -> PidInfoFlavor {
        PidInfoFlavor::RegionInfo
    }
}

pub(super) fn footprint_parts() -> FootprintParts {
    let dirty = dirty_bytes_by_tag();
    if dirty.is_empty() {
        return FootprintParts::default();
    }
    let held = |tags: &[u32]| -> u64 { tags.iter().filter_map(|tag| dirty.get(tag)).sum() };
    let gpu = own_memory::graphics_ledger_bytes().map_or_else(
        || held(&[IOSURFACE_TAG, IOACCELERATOR_TAG]),
        |ledger| ledger + held(&[IOSURFACE_TAG]),
    );
    FootprintParts {
        gpu: Some(gpu),
        heap: Some(HeapMemory {
            held: held(&MALLOC_TAGS),
            in_use: own_memory::heap_in_use_bytes(),
        }),
    }
}

/// The regions of this process's own map; the shared library cache, one
/// submap of thousands, is passed over whole.
fn dirty_bytes_by_tag() -> HashMap<u32, u64> {
    let page_size = rustix::param::page_size() as u64;
    let mut dirty: HashMap<u32, u64> = HashMap::new();
    let mut address = 0;
    while let Ok(region) = pidinfo::<MemoryRegion>(own_pid(), address) {
        let pages = u64::from(region.pages_dirtied) + u64::from(region.pages_swapped_out);
        *dirty.entry(region.user_tag).or_default() += pages * page_size;
        let Some(next) = region
            .address
            .checked_add(region.size)
            .filter(|&next| next > address)
        else {
            break;
        };
        address = next;
    }
    dirty
}

#[cfg(test)]
mod tests {
    use multishell_test_support::rerun::is_rerun_holding;

    use super::*;

    // In a process of its own, as a test beside it frees megabytes meanwhile.
    #[test]
    fn the_heap_grows_by_what_is_written_into_an_allocation() {
        const WRITTEN: usize = 64 << 20;
        let test =
            "resource_usage::macos::tests::the_heap_grows_by_what_is_written_into_an_allocation";
        if !is_rerun_holding(&[], test) {
            return;
        }
        let before = footprint_parts().heap.unwrap().held;
        let held = std::hint::black_box(vec![7_u8; WRITTEN]);

        let after = footprint_parts().heap.unwrap().held;

        assert!(
            after >= before + WRITTEN as u64 / 2,
            "{before} then {after}"
        );
        drop(held);
    }

    #[test]
    fn the_systems_memory_pressure_is_one_of_its_levels() {
        assert!(memory_pressure().is_some());
    }

    #[test]
    fn wakeups_are_counted_with_the_package_idle_ones_inside_them() {
        let activity = activity();
        assert!(activity.interrupt_wakeups.unwrap() >= activity.package_idle_wakeups.unwrap());
    }
}
