//! Marks for the profiler of the system.

#[cfg(target_os = "macos")]
mod point_of_interest;

/// On the profiler's timeline, where the system has one: Instruments on macOS.
pub fn signpost(name: &str) {
    #[cfg(target_os = "macos")]
    point_of_interest::mark_point_of_interest(name);
    #[cfg(not(target_os = "macos"))]
    let _ = name;
}
