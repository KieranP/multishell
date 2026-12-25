//! The last second's CPU, memory and disk and the last minute of each, for the
//! sidebar's three cells. Live while Debug Info is paused.

use super::figure_text::{self, no_value};
use super::metric::DebugMetric;
use super::range::DebugRange;
use super::timeline_slot::TimelineSlot;
use crate::debug_tools::DebugSample;
use crate::words::t;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct QuickStats {
    /// The app and every child process.
    cpu_percent: Option<f64>,
    memory: Option<u64>,
    /// Read and written by the app.
    disk_per_second: Option<f64>,
    pub(super) cpu_trend: Trend,
    /// Between the minute's lowest and highest, not from zero: a few hundred
    /// megabytes on two gigabytes is otherwise a flat line.
    pub(super) memory_trend: Trend,
    pub(super) disk_trend: Trend,
}

/// A minute's readings as shares of the height, oldest first, with `None` for a
/// second that had none.
pub(super) type Trend = Vec<Option<f64>>;

pub(super) const SAMPLE_COUNT: usize = DebugRange::OneMinute.sample_count();

impl QuickStats {
    /// `samples` oldest first.
    pub(super) fn of<'a>(samples: impl Iterator<Item = &'a DebugSample>) -> QuickStats {
        let seconds: Vec<_> = samples
            .filter_map(|sample| TimelineSlot::of(&[sample]))
            .collect();
        let latest = seconds.last();
        let readings = |of: fn(&TimelineSlot) -> Option<f64>| seconds.iter().map(of).collect();
        QuickStats {
            cpu_percent: latest.and_then(TimelineSlot::total_cpu_percent),
            memory: latest.and_then(TimelineSlot::total_memory),
            disk_per_second: latest.and_then(TimelineSlot::disk_per_second),
            cpu_trend: shares_of_scale(readings(TimelineSlot::total_cpu_percent), DebugMetric::Cpu),
            memory_trend: shares_between_extremes(readings(|slot| {
                slot.total_memory().map(|memory| memory as f64)
            })),
            disk_trend: shares_of_scale(readings(TimelineSlot::disk_per_second), DebugMetric::Disk),
        }
    }

    pub(super) fn cpu_text(&self) -> String {
        self.cpu_percent.map_or_else(no_value, figure_text::percent)
    }

    pub(super) fn memory_text(&self) -> String {
        self.memory
            .map_or_else(no_value, figure_text::compact_memory)
    }

    /// Bytes alone: the cell's title carries the "/s", which the narrowest
    /// sidebar has no room for beside the widest figures.
    pub(super) fn disk_text(&self) -> String {
        self.disk_per_second.map_or_else(no_value, |rate| {
            figure_text::compact_memory(rate.max(0.0).round() as u64)
        })
    }

    /// The three cells as the one button they are.
    pub(super) fn spoken(&self) -> String {
        let parts = [
            Some(t!("debug-title")),
            self.cpu_percent
                .map(|_| t!("spoken-cpu", percent = self.cpu_text())),
            self.memory
                .map(|_| t!("spoken-memory", memory = self.memory_text())),
            self.disk_per_second
                .map(|_| t!("spoken-disk-per-second", memory = self.disk_text())),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

fn shares_of_scale(readings: Trend, metric: DebugMetric) -> Trend {
    let peak = readings.iter().flatten().copied().fold(0.0, f64::max);
    let scale = metric.scale_for(peak);
    each_reading(readings, |reading| (reading / scale).min(1.0))
}

fn shares_between_extremes(readings: Trend) -> Trend {
    let lowest = readings.iter().flatten().copied().fold(f64::MAX, f64::min);
    let highest = readings.iter().flatten().copied().fold(0.0, f64::max);
    each_reading(readings, |reading| {
        if highest > lowest {
            (reading - lowest) / (highest - lowest)
        } else {
            0.5
        }
    })
}

fn each_reading(readings: Trend, share_of: impl Fn(f64) -> f64) -> Trend {
    readings
        .into_iter()
        .map(|reading| reading.map(&share_of))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::debug_tools::tests::sample;

    fn reading(sequence: usize, children_cpu: f64, disk: u64) -> DebugSample {
        let mut reading = sample(sequence);
        reading.app_cpu_percent = Some(10.0);
        reading.children_cpu_percent = children_cpu;
        reading.app_memory = Some(400);
        reading.children_memory = 1_000 + sequence as u64;
        reading.activity.disk_bytes_read = Some(disk / 4);
        reading.activity.disk_bytes_written = Some(disk - disk / 4);
        reading
    }

    #[test]
    fn the_cells_read_the_last_second_and_the_minute_up_to_it() {
        let samples: Vec<_> = (0..60)
            .map(|second| {
                let disk = if second == 59 { 128_000 } else { 0 };
                reading(second, (second % 3) as f64, disk)
            })
            .collect();
        let stats = QuickStats::of(samples.iter());

        assert_eq!(stats.cpu_text(), "12%");
        assert_eq!(stats.memory, Some(400 + 1_059));
        assert_eq!(stats.disk_text(), "125 KB");
        assert_eq!(stats.cpu_trend.len(), 60);
        assert_eq!(stats.cpu_trend.last(), Some(&Some(0.12)));
        assert_eq!(stats.memory_trend.first(), Some(&Some(0.0)));
        assert_eq!(stats.memory_trend.last(), Some(&Some(1.0)));
        let disk = stats.disk_trend.last().copied().flatten().unwrap();
        assert!((disk - 1.0 / 1.1).abs() < 0.0001);
        assert_eq!(
            stats.spoken(),
            "Debug Info, 12% CPU, 1 KB memory, 125 KB of disk a second"
        );
    }

    #[test]
    fn disk_is_a_rate_over_the_time_the_sample_covered() {
        let held = DebugSample {
            elapsed: Duration::from_secs(4),
            ..reading(0, 0.0, 8_000)
        };
        assert_eq!(
            QuickStats::of([&held].into_iter()).disk_per_second,
            Some(2_000.0)
        );
    }

    #[test]
    fn a_minute_of_flat_memory_runs_across_the_middle_not_along_the_floor() {
        let flat = sample(0);
        let flat = DebugSample {
            app_memory: Some(400),
            ..flat
        };
        let stats = QuickStats::of([&flat, &flat].into_iter());
        assert_eq!(stats.memory_trend, [Some(0.5), Some(0.5)]);
    }

    #[test]
    fn before_the_first_sample_each_cell_shows_a_dash_and_the_button_says_its_name_alone() {
        let stats = QuickStats::of(std::iter::empty());
        let dash = "\u{2013}";
        let texts = [stats.cpu_text(), stats.memory_text(), stats.disk_text()];
        assert_eq!(texts, [dash, dash, dash]);
        assert_eq!(stats.spoken(), "Debug Info");
    }

    #[test]
    fn the_widest_figures_are_written_short() {
        let mut widest = reading(0, 1_000.0, 1_073_000_000);
        widest.app_cpu_percent = Some(234.0);
        widest.app_memory = Some(1_023_400_000);
        widest.children_memory = 15_920_000_000;
        let stats = QuickStats::of([&widest].into_iter());
        let texts = [stats.cpu_text(), stats.memory_text(), stats.disk_text()];
        assert_eq!(texts, ["1234%", "15.78 GB", "1,023.3 MB"]);
    }

    #[test]
    fn a_second_with_no_reading_leaves_a_gap_in_its_trend() {
        let samples = [reading(0, 0.0, 0), sample(1)];
        let stats = QuickStats::of(samples.iter());
        assert_eq!(stats.cpu_trend, [Some(0.1), None]);
        assert_eq!(stats.memory_trend, [Some(0.5), None]);
    }
}
