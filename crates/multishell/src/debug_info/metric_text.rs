//! What a tile says: its name, its value and the line under it.

use multishell_daemon::WorkTally;
use multishell_daemon::resource_usage::MemoryPressure;

use super::figure_text::{self, no_value};
use super::metric::{DebugMetric, DebugSeries};
use super::timeline_slot::TimelineSlot;
use crate::words::t;

impl DebugSeries {
    /// Its name in the legend, so no band is told by colour alone.
    pub(super) fn title(self) -> String {
        match self {
            DebugSeries::App => t!("debug-series-app"),
            DebugSeries::AppTerminals | DebugSeries::TerminalThreads => {
                t!("debug-series-terminals")
            }
            DebugSeries::ChildProcesses => t!("debug-series-child-processes"),
            DebugSeries::DiskRead => t!("debug-series-disk-read"),
            DebugSeries::DiskWritten => t!("debug-series-disk-written"),
            DebugSeries::MainThread => t!("debug-series-main-thread"),
            DebugSeries::OtherInterruptWakeups => t!("debug-series-other-interrupt-wakeups"),
            DebugSeries::OtherThreads => t!("debug-series-other-threads"),
            DebugSeries::PackageIdleWakeups => t!("debug-series-package-idle-wakeups"),
        }
    }
}

impl DebugMetric {
    pub(super) fn title(self) -> String {
        match self {
            DebugMetric::FrameRate => t!("debug-metric-frame-rate"),
            DebugMetric::Cpu => t!("debug-metric-cpu"),
            DebugMetric::Memory => t!("debug-metric-memory"),
            DebugMetric::MemoryPressure => t!("debug-metric-memory-pressure"),
            DebugMetric::Wakeups => t!("debug-metric-wakeups"),
            DebugMetric::Disk => t!("debug-metric-disk"),
            DebugMetric::StateReports => t!("debug-metric-state-reports"),
            DebugMetric::CliActivity => t!("debug-metric-cli-activity"),
            DebugMetric::FileEvents => t!("debug-metric-file-events"),
            DebugMetric::Threads => t!("debug-metric-threads"),
            DebugMetric::OpenFiles => t!("debug-metric-open-files"),
            DebugMetric::PeakMemory => t!("debug-metric-peak-memory"),
        }
    }

    pub(super) fn value_text(self, slot: Option<&TimelineSlot>) -> String {
        slot.and_then(|slot| self.read_value(slot))
            .unwrap_or_else(no_value)
    }

    fn read_value(self, slot: &TimelineSlot) -> Option<String> {
        match self {
            DebugMetric::FrameRate => slot.frames_per_second.map(figure_text::frames_per_second),
            DebugMetric::Cpu => slot.total_cpu_percent().map(figure_text::percent),
            DebugMetric::Memory => slot.total_memory().map(figure_text::memory),
            DebugMetric::MemoryPressure => slot.memory_pressure.map(pressure_title),
            DebugMetric::Wakeups => slot
                .interrupt_wakeups_per_second
                .map(figure_text::per_second),
            DebugMetric::Disk => slot.disk_per_second().map(figure_text::bytes_per_second),
            DebugMetric::StateReports => {
                Some(figure_text::per_second(slot.state_reports_per_second))
            }
            DebugMetric::CliActivity => Some(figure_text::per_second(slot.runs_started_per_second)),
            DebugMetric::FileEvents => slot.file_events_per_second.map(figure_text::per_second),
            DebugMetric::Threads => slot.thread_count.map(|count| count.to_string()),
            DebugMetric::OpenFiles => slot.open_file_count.map(|count| count.to_string()),
            DebugMetric::PeakMemory => slot.peak_memory.map(figure_text::memory),
        }
    }

    /// Each band's share where the tile splits, or what a figure counts where
    /// its name alone does not say.
    pub(super) fn detail_text(self, slot: &TimelineSlot) -> Option<String> {
        let percent = |figure: Option<f64>| figure.map_or_else(no_value, figure_text::percent);
        let memory = |figure: Option<u64>| figure.map_or_else(no_value, figure_text::memory);
        match self {
            DebugMetric::Cpu => Some(t!(
                "debug-split-cpu",
                main = percent(slot.main_thread_cpu_percent),
                terminals = percent(slot.terminals_cpu_percent),
                other = percent(slot.other_threads_cpu_percent()),
                children = percent(Some(slot.children_cpu_percent))
            )),
            DebugMetric::Memory => Some(t!(
                "debug-split-memory",
                app = memory(slot.app_memory_outside_terminals()),
                terminals = memory(slot.terminal_memory_within_app()),
                children = memory(Some(slot.children_memory))
            )),
            DebugMetric::MemoryPressure if cfg!(target_os = "macos") => {
                Some(t!("debug-memory-pressure-detail"))
            }
            DebugMetric::MemoryPressure => Some(t!("debug-memory-pressure-detail-linux")),
            DebugMetric::Wakeups => {
                let rate =
                    |figure: Option<f64>| figure.map_or_else(no_value, figure_text::per_second);
                slot.interrupt_wakeups_per_second.map(|interrupts| {
                    t!(
                        "debug-split-wakeups",
                        interrupts = rate(Some(interrupts)),
                        idle = rate(slot.package_idle_wakeups_per_second)
                    )
                })
            }
            DebugMetric::Disk => Some(t!(
                "debug-split-disk",
                read = figure_text::bytes_per_second(slot.disk_read_per_second?),
                written = figure_text::bytes_per_second(slot.disk_written_per_second?)
            )),
            DebugMetric::StateReports => mean_duration(&slot.state_reports).map(|mean| {
                t!(
                    "debug-reports-handled",
                    mean = figure_text::duration(mean),
                    slowest = figure_text::duration(slot.state_reports.slowest_duration)
                )
            }),
            DebugMetric::CliActivity => (slot.runs_under_way > 0)
                .then(|| t!("debug-runs-under-way", count = slot.runs_under_way)),
            DebugMetric::FileEvents => Some(t!("debug-file-events-detail")),
            DebugMetric::OpenFiles => Some(t!("debug-open-files-detail")),
            DebugMetric::PeakMemory => Some(t!("debug-peak-memory-detail")),
            DebugMetric::FrameRate | DebugMetric::Threads => None,
        }
    }
}

fn mean_duration(tally: &WorkTally) -> Option<std::time::Duration> {
    u32::try_from(tally.count)
        .ok()
        .and_then(|count| tally.total_duration.checked_div(count))
}

fn pressure_title(pressure: MemoryPressure) -> String {
    match pressure {
        MemoryPressure::Normal => t!("debug-pressure-normal"),
        MemoryPressure::Warning => t!("debug-pressure-warning"),
        MemoryPressure::Critical => t!("debug-pressure-critical"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::timeline_slot::tests::slot_of;
    use super::*;
    use crate::debug_tools::tests::{sample, thread_cpu_of};

    fn busy_slot() -> TimelineSlot {
        let mut second = sample(0);
        second.runs_started = 3;
        second.app_cpu_percent = Some(10.0);
        second.children_cpu_percent = 25.0;
        second.thread_cpu = Some(thread_cpu_of(6, 3));
        second.app_memory = Some(400);
        second.terminal_memory = 150;
        second.children_memory = 900;
        second.activity.disk_bytes_read = Some(100);
        second.activity.disk_bytes_written = Some(200);
        second.activity.interrupt_wakeups = Some(30);
        second.activity.package_idle_wakeups = Some(8);
        second.memory_pressure = Some(MemoryPressure::Warning);
        second.open_file_count = Some(63);
        slot_of(&[second])
    }

    #[test]
    fn a_split_tile_says_each_bands_share_under_its_total() {
        let slot = busy_slot();
        let said = |metric: DebugMetric| {
            (
                metric.value_text(Some(&slot)),
                metric.detail_text(&slot).unwrap(),
            )
        };
        assert_eq!(
            said(DebugMetric::Cpu),
            (
                "35%".to_owned(),
                "Main 6% · Terminals 3% · Other 1% · Child processes 25%".to_owned()
            )
        );
        assert_eq!(
            said(DebugMetric::Memory).1,
            "App 250 bytes · Terminals 150 bytes · Child processes 900 bytes"
        );
        assert_eq!(
            said(DebugMetric::Wakeups),
            (
                "30/s".to_owned(),
                "Interrupt 30/s, of which package idle 8/s".to_owned()
            )
        );
        assert_eq!(
            said(DebugMetric::Disk),
            (
                "300 bytes/s".to_owned(),
                "Read 100 bytes/s · Written 200 bytes/s".to_owned()
            )
        );
    }

    #[test]
    fn counts_read_as_plain_numbers_and_the_pressure_by_its_level() {
        let slot = busy_slot();
        assert_eq!(DebugMetric::Threads.value_text(Some(&slot)), "2");
        assert_eq!(DebugMetric::OpenFiles.value_text(Some(&slot)), "63");
        assert_eq!(
            DebugMetric::MemoryPressure.value_text(Some(&slot)),
            "Warning"
        );
    }

    #[test]
    fn a_tile_with_no_reading_or_nothing_under_way_says_so() {
        let slot = busy_slot();
        assert_eq!(DebugMetric::FrameRate.value_text(Some(&slot)), "\u{2013}");
        assert_eq!(DebugMetric::CliActivity.value_text(Some(&slot)), "3/s");
        assert_eq!(DebugMetric::CliActivity.detail_text(&slot), None);
        assert_eq!(DebugMetric::StateReports.detail_text(&slot), None);

        let unread = slot_of(&[sample(0)]);
        assert_eq!(DebugMetric::Wakeups.detail_text(&unread), None);
        assert_eq!(
            DebugMetric::Cpu.detail_text(&unread).unwrap(),
            "Main \u{2013} · Terminals \u{2013} · Other \u{2013} · Child processes 0%"
        );
    }

    #[test]
    fn every_tile_says_no_value_before_its_first_sample() {
        for metric in DebugMetric::ALL {
            assert_eq!(metric.value_text(None), "\u{2013}", "{metric:?}");
        }
    }

    #[test]
    fn runs_under_way_and_how_long_reports_took_are_said_under_their_rates() {
        let mut second = sample(0);
        second.runs_under_way = 2;
        second.state_reports.add(Duration::from_millis(2), 0);
        second.state_reports.add(Duration::from_millis(6), 0);
        let slot = slot_of(&[second]);
        assert_eq!(
            DebugMetric::CliActivity.detail_text(&slot).unwrap(),
            "2 running"
        );
        assert_eq!(
            DebugMetric::StateReports.detail_text(&slot).unwrap(),
            "Handled in 4 ms mean, 6 ms slowest"
        );
    }
}
