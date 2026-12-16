//! Debug Info's tiles, and what each draws of a slot: its bands, its scale and
//! what colours its value.

use multishell_daemon::resource_usage::MemoryPressure;

use super::smoothness::Smoothness;
use super::timeline_slot::TimelineSlot;

/// The least a disk chart tops out at, so a few written bytes do not fill it.
const DISK_SCALE_FLOOR: f64 = 64.0 * 1024.0;
/// Over the peak of a chart whose level would else run along its top.
const HEADROOM: f64 = 1.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DebugMetric {
    FrameRate,
    Cpu,
    Memory,
    MemoryPressure,
    Wakeups,
    Disk,
    StateReports,
    CliActivity,
    FileEvents,
    Threads,
    OpenFiles,
    PeakMemory,
}

/// One coloured band of a split tile, named in its legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DebugSeries {
    App,
    AppTerminals,
    ChildProcesses,
    DiskRead,
    DiskWritten,
    MainThread,
    OtherInterruptWakeups,
    OtherThreads,
    PackageIdleWakeups,
    TerminalThreads,
}

/// How a tile's value is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValueTone {
    Plain,
    Caution,
    Alarm,
}

impl DebugMetric {
    /// The most telling of a slow app first: Docs/design/debug-tools.md.
    pub(super) const ALL: [DebugMetric; 12] = [
        DebugMetric::FrameRate,
        DebugMetric::Cpu,
        DebugMetric::Memory,
        DebugMetric::MemoryPressure,
        DebugMetric::Wakeups,
        DebugMetric::Disk,
        DebugMetric::StateReports,
        DebugMetric::CliActivity,
        DebugMetric::FileEvents,
        DebugMetric::Threads,
        DebugMetric::OpenFiles,
        DebugMetric::PeakMemory,
    ];

    /// The bands a split tile stacks, bottom to top; empty for one series.
    pub(super) fn series(self) -> &'static [DebugSeries] {
        use DebugSeries::*;
        match self {
            DebugMetric::Cpu => &[MainThread, TerminalThreads, OtherThreads, ChildProcesses],
            DebugMetric::Memory => &[App, AppTerminals, ChildProcesses],
            DebugMetric::Wakeups => &[PackageIdleWakeups, OtherInterruptWakeups],
            DebugMetric::Disk => &[DiskRead, DiskWritten],
            _ => &[],
        }
    }

    /// A count a second, drawn as bars; the rest are levels, drawn as areas.
    pub(super) fn draws_bars(self) -> bool {
        matches!(
            self,
            DebugMetric::CliActivity | DebugMetric::StateReports | DebugMetric::FileEvents
        )
    }

    /// One value a band, bottom to top, or an unsplit tile's one; `None` where
    /// the slot has no reading. CPU no thread was read for counts as the other threads'.
    pub(super) fn values(self, slot: &TimelineSlot) -> Option<Vec<f64>> {
        let one = |value: f64| vec![value];
        match self {
            DebugMetric::FrameRate => slot.frames_per_second.map(one),
            DebugMetric::Cpu => {
                let app = slot.app_cpu_percent?;
                Some(vec![
                    slot.main_thread_cpu_percent.unwrap_or_default(),
                    slot.terminals_cpu_percent.unwrap_or_default(),
                    slot.other_threads_cpu_percent().unwrap_or(app),
                    slot.children_cpu_percent,
                ])
            }
            DebugMetric::Memory => Some(vec![
                slot.app_memory_outside_terminals()? as f64,
                slot.terminal_memory_within_app()? as f64,
                slot.children_memory as f64,
            ]),
            DebugMetric::MemoryPressure => slot.memory_pressure.map(pressure_height).map(one),
            DebugMetric::Wakeups => {
                let interrupts = slot.interrupt_wakeups_per_second?;
                let package_idle = slot.package_idle_wakeups_per_second.unwrap_or_default();
                Some(vec![package_idle, (interrupts - package_idle).max(0.0)])
            }
            DebugMetric::Disk => Some(vec![
                slot.disk_read_per_second?,
                slot.disk_written_per_second?,
            ]),
            DebugMetric::StateReports => Some(one(slot.state_reports_per_second)),
            DebugMetric::CliActivity => Some(one(slot.runs_started_per_second)),
            DebugMetric::FileEvents => slot.file_events_per_second.map(one),
            DebugMetric::Threads => slot.thread_count.map(|count| one(count as f64)),
            DebugMetric::OpenFiles => slot.open_file_count.map(|count| one(count as f64)),
            DebugMetric::PeakMemory => slot.peak_memory.map(|bytes| one(bytes as f64)),
        }
    }

    /// The frame rate by how smooth the slot was, the pressure by its level.
    pub(super) fn value_tone(self, slot: &TimelineSlot) -> ValueTone {
        match self {
            DebugMetric::FrameRate => match slot.smoothness() {
                Smoothness::Smooth => ValueTone::Plain,
                Smoothness::Hitched => ValueTone::Caution,
                Smoothness::Stalled => ValueTone::Alarm,
            },
            DebugMetric::MemoryPressure => match slot.memory_pressure {
                None | Some(MemoryPressure::Normal) => ValueTone::Plain,
                Some(MemoryPressure::Warning) => ValueTone::Caution,
                Some(MemoryPressure::Critical) => ValueTone::Alarm,
            },
            _ => ValueTone::Plain,
        }
    }

    /// The top of the chart for a peak, never so low that a quiet second fills
    /// it: a frame rate in whole 60s, one core, ten runs, five reports.
    pub(super) fn scale_for(self, peak: f64) -> f64 {
        match self {
            DebugMetric::FrameRate => ((peak / 60.0).ceil() * 60.0).max(60.0),
            DebugMetric::Cpu => peak.max(100.0),
            DebugMetric::MemoryPressure => pressure_height(MemoryPressure::Critical),
            DebugMetric::Wakeups | DebugMetric::CliActivity => peak.max(10.0),
            DebugMetric::StateReports | DebugMetric::FileEvents => peak.max(5.0),
            DebugMetric::Disk => (peak * HEADROOM).max(DISK_SCALE_FLOOR),
            DebugMetric::Memory
            | DebugMetric::Threads
            | DebugMetric::OpenFiles
            | DebugMetric::PeakMemory => (peak * HEADROOM).max(1.0),
        }
    }
}

fn pressure_height(pressure: MemoryPressure) -> f64 {
    match pressure {
        MemoryPressure::Normal => 1.0,
        MemoryPressure::Warning => 2.0,
        MemoryPressure::Critical => 3.0,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::timeline_slot::tests::slot_of;
    use super::*;
    use crate::debug_tools::tests::sample;

    #[test]
    fn a_frame_rate_scales_to_whole_sixties_and_cpu_to_at_least_one_core() {
        assert_eq!(DebugMetric::FrameRate.scale_for(0.0), 60.0);
        assert_eq!(DebugMetric::FrameRate.scale_for(61.0), 120.0);
        assert_eq!(DebugMetric::Cpu.scale_for(40.0), 100.0);
        assert_eq!(DebugMetric::Cpu.scale_for(250.0), 250.0);
        assert_eq!(DebugMetric::StateReports.scale_for(1.0), 5.0);
    }

    #[test]
    fn the_pressure_tile_tops_out_at_critical() {
        let mut second = sample(0);
        second.memory_pressure = Some(MemoryPressure::Critical);
        let values = DebugMetric::MemoryPressure.values(&slot_of(&[second]));
        assert_eq!(
            values.unwrap(),
            [DebugMetric::MemoryPressure.scale_for(0.0)]
        );
    }

    #[test]
    fn a_tile_gives_one_value_a_band_and_none_where_the_system_would_not_say() {
        let unread = slot_of(&[sample(0)]);
        let mut read = sample(0);
        read.frame_rate.frames_per_second = Some(60.0);
        read.app_cpu_percent = Some(1.0);
        read.app_memory = Some(1);
        read.peak_memory = Some(1);
        read.memory_pressure = Some(MemoryPressure::Normal);
        read.activity.disk_bytes_read = Some(1);
        read.activity.disk_bytes_written = Some(1);
        read.activity.interrupt_wakeups = Some(1);
        read.open_file_count = Some(1);
        read.file_event_count = Some(1);
        read.thread_cpu = Some(crate::debug_tools::tests::thread_cpu_of(1, 1));
        let read = slot_of(&[read]);

        for metric in DebugMetric::ALL {
            let values = metric.values(&read).unwrap();
            assert_eq!(values.len(), metric.series().len().max(1), "{metric:?}");
            let is_always_counted =
                matches!(metric, DebugMetric::StateReports | DebugMetric::CliActivity);
            assert_eq!(
                metric.values(&unread).is_some(),
                is_always_counted,
                "{metric:?}"
            );
        }
    }

    #[test]
    fn cpu_whose_threads_went_unread_still_adds_up() {
        let mut second = sample(0);
        second.app_cpu_percent = Some(30.0);
        second.children_cpu_percent = 5.0;
        let values = DebugMetric::Cpu.values(&slot_of(&[second])).unwrap();
        assert_eq!(values, [0.0, 0.0, 30.0, 5.0]);
    }

    #[test]
    fn only_the_frame_rate_and_the_pressure_are_coloured() {
        let mut second = sample(0);
        second.frame_rate.longest_frame = Some(Duration::from_millis(150));
        second.memory_pressure = Some(MemoryPressure::Critical);
        let stalled = slot_of(&[second]);
        for metric in DebugMetric::ALL {
            let is_coloured =
                matches!(metric, DebugMetric::FrameRate | DebugMetric::MemoryPressure);
            let tone = if is_coloured {
                ValueTone::Alarm
            } else {
                ValueTone::Plain
            };
            assert_eq!(metric.value_tone(&stalled), tone, "{metric:?}");
        }
    }
}
