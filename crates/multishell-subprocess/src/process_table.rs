//! What the kernel's table says of one process, or of the children of one.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "macos")]
use macos as sys;

pub struct ProcessRecord {
    pub parent: i32,
    /// The executable's name, cut to 15 bytes on Linux.
    pub name: String,
}

pub fn process_record(pid: i32) -> Option<ProcessRecord> {
    if pid <= 0 {
        return None;
    }
    sys::record(pid)
}

pub fn child_processes(pid: i32) -> Vec<i32> {
    if pid <= 0 {
        return Vec::new();
    }
    sys::children(pid)
}

/// The words a process was started with, `None` where they are not ours to read.
pub fn process_arguments(pid: i32) -> Option<Vec<String>> {
    sys::arguments(pid)
}
