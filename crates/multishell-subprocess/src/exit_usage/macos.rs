use libproc::pid_rusage::{RUsageInfoV4, pidrusage};

use super::ExitUsage;
use crate::kernel_values::cpu_time;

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
