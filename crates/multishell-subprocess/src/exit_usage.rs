//! What a program used, read once it has exited and before it is reaped.
//! See docs/design/debug-tools.md for what each figure takes in.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::time::Duration;

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
pub(crate) use linux::ExitWatch;
#[cfg(target_os = "macos")]
pub(crate) use macos::ExitWatch;

/// What a program used over its whole life, the ones it ran left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitUsage {
    pub pid: i32,
    pub cpu_time: Duration,
    /// `None` on Linux of a run too short to be looked at.
    pub peak_footprint: Option<u64>,
}
