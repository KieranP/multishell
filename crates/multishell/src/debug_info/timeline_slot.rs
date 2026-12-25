//! The seconds one point of a chart stands for, combined the way each chart
//! reads them: the worst frame, the mean rate, the latest memory.

use std::time::{Duration, SystemTime};

use multishell_daemon::WorkTally;
use multishell_platform::resource_usage::MemoryPressure;

use super::smoothness::Smoothness;
use crate::debug_tools::{DebugSample, ThreadCpu, ThreadGroup};

/// A figure no sample in it had is `None`, never zero.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TimelineSlot {
    pub(super) started_at: SystemTime,
    /// The slowest second's, so a dip shows at every range.
    pub(super) frames_per_second: Option<f64>,
    pub(super) longest_frame: Option<Duration>,
    pub(super) runs_started_per_second: f64,
    pub(super) runs_under_way: u64,
    pub(super) app_cpu_percent: Option<f64>,
    pub(super) children_cpu_percent: f64,
    pub(super) main_thread_cpu_percent: Option<f64>,
    pub(super) terminals_cpu_percent: Option<f64>,
    pub(super) app_memory: Option<u64>,
    pub(super) terminal_memory: u64,
    pub(super) children_memory: u64,
    pub(super) peak_memory: Option<u64>,
    pub(super) state_reports_per_second: f64,
    /// Every report's handling added up, for the mean and the slowest.
    pub(super) state_reports: WorkTally,
    pub(super) disk_read_per_second: Option<f64>,
    pub(super) disk_written_per_second: Option<f64>,
    pub(super) interrupt_wakeups_per_second: Option<f64>,
    pub(super) package_idle_wakeups_per_second: Option<f64>,
    /// The worst any second reached, so a brief warning shows at every range.
    pub(super) memory_pressure: Option<MemoryPressure>,
    pub(super) thread_count: Option<usize>,
    pub(super) open_file_count: Option<usize>,
    pub(super) file_events_per_second: Option<f64>,
}

impl TimelineSlot {
    /// Of samples one after another, oldest first; `None` of none.
    pub(super) fn of(samples: &[&DebugSample]) -> Option<TimelineSlot> {
        let (first, last) = (samples.first()?, samples.last()?);
        let percent_of = |group: ThreadGroup| {
            mean_over_time(samples, |sample| {
                sample.thread_cpu.as_ref()?.percent_of(group)
            })
        };
        let mut state_reports = WorkTally::default();
        for sample in samples {
            state_reports.merge(&sample.state_reports);
        }
        Some(TimelineSlot {
            started_at: first.taken_at,
            frames_per_second: samples
                .iter()
                .filter_map(|sample| sample.frame_rate.frames_per_second)
                .reduce(f64::min),
            longest_frame: samples
                .iter()
                .filter_map(|sample| sample.frame_rate.longest_frame)
                .max(),
            runs_started_per_second: per_second(samples, |sample| Some(sample.runs_started))
                .unwrap_or_default(),
            runs_under_way: last.runs_under_way,
            app_cpu_percent: mean_over_time(samples, |sample| sample.app_cpu_percent),
            children_cpu_percent: mean_over_time(samples, |sample| {
                Some(sample.children_cpu_percent)
            })
            .unwrap_or_default(),
            main_thread_cpu_percent: percent_of(ThreadGroup::Main),
            terminals_cpu_percent: percent_of(ThreadGroup::Terminals),
            app_memory: last.app_memory,
            terminal_memory: last.terminal_memory,
            children_memory: last.children_memory,
            peak_memory: last.peak_memory,
            state_reports_per_second: per_second(samples, |sample| {
                Some(sample.state_reports.count)
            })
            .unwrap_or_default(),
            state_reports,
            disk_read_per_second: per_second(samples, |sample| sample.activity.disk_bytes_read),
            disk_written_per_second: per_second(samples, |sample| {
                sample.activity.disk_bytes_written
            }),
            interrupt_wakeups_per_second: per_second(samples, |sample| {
                sample.activity.interrupt_wakeups
            }),
            package_idle_wakeups_per_second: per_second(samples, |sample| {
                sample.activity.package_idle_wakeups
            }),
            memory_pressure: samples
                .iter()
                .filter_map(|sample| sample.memory_pressure)
                .max(),
            thread_count: last.thread_cpu.as_ref().map(ThreadCpu::thread_count),
            open_file_count: last.open_file_count,
            file_events_per_second: per_second(samples, |sample| sample.file_event_count),
        })
    }

    pub(super) fn smoothness(&self) -> Smoothness {
        Smoothness::of(self.longest_frame)
    }

    pub(super) fn total_cpu_percent(&self) -> Option<f64> {
        Some(self.app_cpu_percent? + self.children_cpu_percent)
    }

    /// What the main thread and the terminals leave of the app's CPU: a thread
    /// that came and went between two readings lands here too.
    pub(super) fn other_threads_cpu_percent(&self) -> Option<f64> {
        let split = self.main_thread_cpu_percent? + self.terminals_cpu_percent?;
        Some((self.app_cpu_percent? - split).max(0.0))
    }

    pub(super) fn total_memory(&self) -> Option<u64> {
        Some(self.app_memory? + self.children_memory)
    }

    /// Never below zero, as the terminals count pages the footprint may not.
    pub(super) fn app_memory_outside_terminals(&self) -> Option<u64> {
        Some(self.app_memory?.saturating_sub(self.terminal_memory))
    }

    pub(super) fn terminal_memory_within_app(&self) -> Option<u64> {
        Some(self.terminal_memory.min(self.app_memory?))
    }

    pub(super) fn disk_per_second(&self) -> Option<f64> {
        Some(self.disk_read_per_second? + self.disk_written_per_second?)
    }
}

/// Over the time covered, not per sample: one a stall held four seconds holds
/// four seconds of CPU.
fn mean_over_time(
    samples: &[&DebugSample],
    figure_of: impl Fn(&DebugSample) -> Option<f64>,
) -> Option<f64> {
    over_time(samples, |sample| {
        figure_of(sample).map(|figure| figure * sample.elapsed.as_secs_f64())
    })
}

fn per_second(
    samples: &[&DebugSample],
    count_of: impl Fn(&DebugSample) -> Option<u64>,
) -> Option<f64> {
    over_time(samples, |sample| count_of(sample).map(|count| count as f64))
}

/// What the samples that have the figure add up to, over their seconds alone.
fn over_time(
    samples: &[&DebugSample],
    amount_of: impl Fn(&DebugSample) -> Option<f64>,
) -> Option<f64> {
    let (amount, seconds) = samples
        .iter()
        .filter_map(|sample| Some((amount_of(sample)?, sample.elapsed.as_secs_f64())))
        .reduce(|(amount, seconds), (more, longer)| (amount + more, seconds + longer))?;
    (seconds > 0.0).then_some(amount / seconds)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::debug_tools::tests::{sample, thread_cpu_of};

    pub(in crate::debug_info) fn slot_of(samples: &[DebugSample]) -> TimelineSlot {
        TimelineSlot::of(&samples.iter().collect::<Vec<_>>()).unwrap()
    }

    fn lasting(seconds: u64, sample: DebugSample) -> DebugSample {
        DebugSample {
            elapsed: Duration::from_secs(seconds),
            ..sample
        }
    }

    #[test]
    fn cpu_is_averaged_over_the_time_each_sample_covered_not_per_sample() {
        let mut idle = sample(0);
        idle.app_cpu_percent = Some(0.0);
        let mut busy = lasting(4, sample(1));
        busy.app_cpu_percent = Some(100.0);
        busy.children_cpu_percent = 50.0;

        let slot = slot_of(&[idle, busy]);

        assert_eq!(slot.app_cpu_percent, Some(80.0));
        assert_eq!(slot.children_cpu_percent, 40.0);
    }

    #[test]
    fn a_rate_is_counted_over_the_time_the_samples_covered() {
        let mut quick = sample(0);
        quick.runs_started = 2;
        quick.state_reports.count = 1;
        quick.activity.disk_bytes_read = Some(1_000);
        quick.activity.interrupt_wakeups = Some(50);
        quick.file_event_count = Some(2);
        let mut held = lasting(4, quick.clone());
        held.runs_started = 10;
        held.state_reports.count = 5;
        held.file_event_count = Some(8);

        let slot = slot_of(&[quick, held]);

        assert_eq!(slot.runs_started_per_second, 12.0 / 5.0);
        assert_eq!(slot.state_reports_per_second, 6.0 / 5.0);
        assert_eq!(slot.disk_read_per_second, Some(400.0));
        assert_eq!(slot.interrupt_wakeups_per_second, Some(20.0));
        assert_eq!(slot.file_events_per_second, Some(2.0));
        assert_eq!(slot.package_idle_wakeups_per_second, None);
    }

    #[test]
    fn a_figure_one_sample_lacks_is_the_others_over_their_own_seconds() {
        let mut read = sample(0);
        read.app_cpu_percent = Some(30.0);
        read.file_event_count = Some(6);

        let slot = slot_of(&[read, lasting(9, sample(1))]);

        assert_eq!(slot.app_cpu_percent, Some(30.0));
        assert_eq!(slot.file_events_per_second, Some(6.0));
    }

    #[test]
    fn the_slowest_seconds_frame_rate_and_the_worst_pressure_stand_for_the_slot() {
        let second = |frames, pressure| {
            let mut second = sample(0);
            second.frame_rate.frames_per_second = frames;
            second.memory_pressure = pressure;
            second
        };
        let slot = slot_of(&[
            second(Some(120.0), Some(MemoryPressure::Normal)),
            second(Some(30.0), Some(MemoryPressure::Warning)),
            second(None, Some(MemoryPressure::Normal)),
        ]);
        assert_eq!(slot.frames_per_second, Some(30.0));
        assert_eq!(slot.memory_pressure, Some(MemoryPressure::Warning));
    }

    #[test]
    fn counts_and_memory_are_the_latest() {
        let second = |peak_memory, open_files| {
            let mut second = sample(0);
            second.peak_memory = Some(peak_memory);
            second.open_file_count = Some(open_files);
            second
        };
        let slot = slot_of(&[second(10, 40), second(20, 41)]);
        assert_eq!(slot.peak_memory, Some(20));
        assert_eq!(slot.open_file_count, Some(41));
    }

    #[test]
    fn the_apps_own_memory_stops_at_zero_where_its_terminals_read_more_than_it_holds() {
        let mut second = sample(0);
        second.app_memory = Some(400);
        second.terminal_memory = 500;
        let slot = slot_of(&[second]);
        assert_eq!(slot.app_memory_outside_terminals(), Some(0));
        assert_eq!(slot.terminal_memory_within_app(), Some(400));
    }

    #[test]
    fn other_threads_are_what_the_main_one_and_the_terminals_leave_of_the_apps_cpu() {
        let other = |app_percent| {
            let mut second = sample(0);
            second.app_cpu_percent = Some(app_percent);
            second.thread_cpu = Some(thread_cpu_of(20, 4));
            slot_of(&[second]).other_threads_cpu_percent().unwrap()
        };
        assert!((other(30.0) - 6.0).abs() < 1e-9);
        assert_eq!(other(10.0), 0.0);
    }
}
