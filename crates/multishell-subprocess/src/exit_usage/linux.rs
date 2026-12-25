use std::time::Duration;

use tokio::time::Instant;

use super::ExitUsage;
use crate::proc_files::{ProcessStat, read_text, status_bytes};

/// tokio's timer is no finer.
const SHORTEST_BETWEEN_LOOKS: Duration = Duration::from_millis(1);
const LONGEST_BETWEEN_LOOKS: Duration = Duration::from_millis(50);
const LOOKS_PER_RUN_SO_FAR: u32 = 16;

/// The peak is read while the program runs. `wait4` has one after the exit, but
/// it is this process's own size where that is larger. docs/design/debug-tools.md.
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
        let status = read_text(format!("/proc/{}/status", self.pid));
        if let Some(peak) = status.and_then(|status| status_bytes(&status, "VmHWM")) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
