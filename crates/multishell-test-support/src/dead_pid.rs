use std::sync::atomic::{AtomicI32, Ordering};

// Past the kernel's largest pid: macOS's PID_MAX is 99999, Linux's limit 2^22.
#[cfg(target_os = "macos")]
const FIRST_DEAD_PID: i32 = 100_000;
#[cfg(target_os = "linux")]
const FIRST_DEAD_PID: i32 = (1 << 22) + 1;

static NEXT_DEAD_PID: AtomicI32 = AtomicI32::new(FIRST_DEAD_PID);

/// A pid no process can hold. A reaped child's pid can go to another test's
/// child meanwhile; this cannot. Each call gives a new one.
pub fn dead_pid() -> i32 {
    NEXT_DEAD_PID.fetch_add(1, Ordering::Relaxed)
}
