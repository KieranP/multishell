//! Each process's share of one core since the last reading.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use multishell_daemon::resource_usage::ProcessUsage;

/// Reads as Activity Monitor's CPU column does: four busy cores are 400.
#[derive(Default)]
pub(super) struct CpuMeter {
    last_cpu_times: HashMap<i32, Duration>,
    last_reading_at: Option<Instant>,
}

impl CpuMeter {
    /// Percent by pid, a process first seen left out: what it spent before
    /// may be from before the last reading.
    pub(super) fn take_reading<'a>(
        &mut self,
        processes: impl Iterator<Item = &'a ProcessUsage>,
        at: Instant,
    ) -> HashMap<i32, f64> {
        let cpu_times: HashMap<i32, Duration> = processes
            .map(|process| (process.pid, process.cpu_time))
            .collect();
        let elapsed = self
            .last_reading_at
            .map(|last| at.saturating_duration_since(last))
            .unwrap_or_default();
        let percents = cpu_times
            .iter()
            .filter_map(|(pid, cpu_time)| {
                let spent = cpu_time.saturating_sub(*self.last_cpu_times.get(pid)?);
                Some((*pid, percent_of_core(spent, elapsed)?))
            })
            .collect();
        self.last_cpu_times = cpu_times;
        self.last_reading_at = Some(at);
        percents
    }
}

/// `None` over no time at all.
pub(super) fn percent_of_core(spent: Duration, elapsed: Duration) -> Option<f64> {
    (!elapsed.is_zero()).then(|| spent.as_secs_f64() / elapsed.as_secs_f64() * 100.0)
}

#[cfg(test)]
mod tests {
    use super::super::sampler::tests::process;
    use super::*;

    #[test]
    fn a_share_is_the_cpu_time_spent_since_the_last_reading_over_the_time_between() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        let first = [process(1, Duration::from_secs(5))];
        assert!(meter.take_reading(first.iter(), start).is_empty());

        let second = [
            process(1, Duration::from_millis(5_500)),
            process(2, Duration::from_secs(9)),
        ];
        let percents = meter.take_reading(second.iter(), start + Duration::from_secs(2));

        assert_eq!(percents, HashMap::from([(1, 25.0)]));
    }

    #[test]
    fn a_pid_reused_with_less_time_than_before_reads_nothing_rather_than_below_zero() {
        let mut meter = CpuMeter::default();
        let start = Instant::now();
        meter.take_reading([process(1, Duration::from_secs(5))].iter(), start);

        let percents = meter.take_reading(
            [process(1, Duration::from_secs(1))].iter(),
            start + Duration::from_secs(1),
        );

        assert_eq!(percents, HashMap::from([(1, 0.0)]));
    }
}
