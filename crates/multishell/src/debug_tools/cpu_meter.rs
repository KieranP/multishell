//! Each process's share of one core since the last reading.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use multishell_platform::resource_usage::ProcessUsage;
use multishell_subprocess::exit_usage::ExitUsage;

/// Reads as Activity Monitor's CPU column does: four busy cores are 400.
#[derive(Default)]
pub(super) struct CpuMeter {
    last_cpu_times: HashMap<i32, Duration>,
    last_reading_at: Option<Instant>,
}

/// In percent of one core.
#[derive(Debug, Default, PartialEq)]
pub(super) struct CpuShares {
    /// A process first seen is left out: what it spent before may be from
    /// before the last reading.
    pub(super) by_pid: HashMap<i32, f64>,
    pub(super) exited: f64,
}

impl CpuMeter {
    /// `exited` are those that ended since the last reading, with all they
    /// spent; what either reading saw of one is not counted again.
    pub(super) fn take_reading<'a>(
        &mut self,
        processes: impl Iterator<Item = &'a ProcessUsage>,
        exited: impl Iterator<Item = &'a ExitUsage>,
        at: Instant,
    ) -> CpuShares {
        let cpu_times: HashMap<i32, Duration> = processes
            .map(|process| (process.pid, process.cpu_time))
            .collect();
        let elapsed = self
            .last_reading_at
            .map(|last| at.saturating_duration_since(last))
            .unwrap_or_default();
        let by_pid = cpu_times
            .iter()
            .filter_map(|(pid, cpu_time)| {
                let spent = cpu_time.saturating_sub(*self.last_cpu_times.get(pid)?);
                Some((*pid, percent_of_core(spent, elapsed)?))
            })
            .collect();
        let exited = exited
            .filter_map(|child| {
                let seen = cpu_times
                    .get(&child.pid)
                    .or_else(|| self.last_cpu_times.get(&child.pid));
                let spent = child
                    .cpu_time
                    .saturating_sub(seen.copied().unwrap_or_default());
                percent_of_core(spent, elapsed)
            })
            .sum();
        self.last_cpu_times = cpu_times;
        self.last_reading_at = Some(at);
        CpuShares { by_pid, exited }
    }
}

/// `None` over no time at all.
pub(super) fn percent_of_core(spent: Duration, elapsed: Duration) -> Option<f64> {
    (!elapsed.is_zero()).then_some(spent.as_secs_f64() / elapsed.as_secs_f64() * 100.0)
}

#[cfg(test)]
mod tests {
    use super::super::sampler::tests::process;
    use super::*;

    fn no_exits() -> std::iter::Empty<&'static ExitUsage> {
        std::iter::empty()
    }

    #[test]
    fn a_share_is_the_cpu_time_spent_since_the_last_reading_over_the_time_between() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        let first = [process(1, Duration::from_secs(5))];
        assert_eq!(
            meter.take_reading(first.iter(), no_exits(), start),
            CpuShares::default()
        );

        let second = [
            process(1, Duration::from_millis(5_500)),
            process(2, Duration::from_secs(9)),
        ];
        let percents =
            meter.take_reading(second.iter(), no_exits(), start + Duration::from_secs(2));

        assert_eq!(percents.by_pid, HashMap::from([(1, 25.0)]));
    }

    #[test]
    fn a_pid_reused_with_less_time_than_before_reads_nothing_rather_than_below_zero() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        meter.take_reading(
            [process(1, Duration::from_secs(5))].iter(),
            no_exits(),
            start,
        );

        let percents = meter.take_reading(
            [process(1, Duration::from_secs(1))].iter(),
            no_exits(),
            start + Duration::from_secs(1),
        );

        assert_eq!(percents.by_pid, HashMap::from([(1, 0.0)]));
    }

    #[test]
    fn an_exited_child_counts_what_neither_reading_saw_of_it() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        let seen_then_gone = process(1, Duration::from_millis(100));
        meter.take_reading([seen_then_gone].iter(), no_exits(), start);
        let exit = |pid, milliseconds| ExitUsage {
            pid,
            cpu_time: Duration::from_millis(milliseconds),
            peak_footprint: None,
        };

        let shares = meter.take_reading(
            [process(3, Duration::from_millis(40))].iter(),
            [exit(1, 150), exit(2, 200), exit(3, 60)].iter(),
            start + Duration::from_secs(1),
        );

        assert!((shares.exited - 27.0).abs() < 1e-9, "{shares:?}");
    }
}
