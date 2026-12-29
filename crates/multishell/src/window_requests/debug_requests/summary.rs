//! `multishell debug samples --summary`: each reading's least, mean and most, and
//! what was done in the samples added up.

use multishell_daemon::WorkTally;
use serde_json::{Value, json};

use super::records::{milliseconds, pressure_word, work_record};
use crate::debug_tools::{DebugSample, ThreadCpu, ThreadGroup};
use crate::json_record::without_missing;

/// Of samples oldest first. What none of them had a reading of is left out.
pub(super) fn summary_record(samples: &[&DebugSample]) -> Value {
    let spread = |reading: &dyn Fn(&DebugSample) -> Option<f64>| spread(samples, reading);
    let percent_of =
        |group: ThreadGroup| spread(&move |sample| sample.thread_cpu.as_ref()?.percent_of(group));
    let per_second = |count: &dyn Fn(&DebugSample) -> Option<u64>| {
        spread(&|sample| {
            let seconds = sample.elapsed.as_secs_f64();
            count(sample)
                .filter(|_| seconds > 0.0)
                .map(|count| count as f64 / seconds)
        })
    };
    let worked = |tally: fn(&DebugSample) -> &WorkTally| {
        let mut all = WorkTally::default();
        samples.iter().for_each(|sample| all.merge(tally(sample)));
        all
    };
    let state_reports = worked(|sample| &sample.state_reports);
    let file_events = samples.iter().filter_map(|sample| sample.file_event_count);
    let marks: Vec<Value> = samples
        .iter()
        .flat_map(|sample| {
            let marked = |name| json!({ "sample": sample.sequence, "name": name });
            sample.marks.iter().map(marked)
        })
        .collect();
    without_missing(json!({
        "sampleCount": samples.len(),
        "firstSample": samples.first().map(|sample| sample.sequence),
        "lastSample": samples.last().map(|sample| sample.sequence),
        "seconds": samples.iter().map(|sample| sample.elapsed.as_secs_f64()).sum::<f64>(),
        "framesPerSecond": spread(&|sample| sample.frame_rate.frames_per_second),
        "longestFrameMilliseconds":
            spread(&|sample| sample.frame_rate.longest_frame.map(milliseconds)),
        "appCPUPercent": spread(&|sample| sample.app_cpu_percent),
        "childrenCPUPercent": spread(&|sample| Some(sample.children_cpu_percent)),
        "appMemory": spread(&|sample| sample.app_memory.map(|bytes| bytes as f64)),
        "terminalMemory": spread(&|sample| Some(sample.terminal_memory as f64)),
        "childrenMemory": spread(&|sample| Some(sample.children_memory as f64)),
        "mainThreadCPUPercent": percent_of(ThreadGroup::Main),
        "terminalThreadsCPUPercent": percent_of(ThreadGroup::Terminals),
        "diskBytesReadPerSecond": per_second(&|sample| sample.activity.disk_bytes_read),
        "diskBytesWrittenPerSecond": per_second(&|sample| sample.activity.disk_bytes_written),
        "interruptWakeupsPerSecond": per_second(&|sample| sample.activity.interrupt_wakeups),
        "packageIdleWakeupsPerSecond": per_second(&|sample| sample.activity.package_idle_wakeups),
        "threads": spread(&|sample| {
            sample.thread_cpu.as_ref().map(|threads| ThreadCpu::thread_count(threads) as f64)
        }),
        "openDescriptors": spread(&|sample| sample.open_file_count.map(|count| count as f64)),
        "peakMemory": samples.iter().filter_map(|sample| sample.peak_memory).max(),
        "memoryPressure":
            samples.iter().filter_map(|sample| sample.memory_pressure).max().map(pressure_word),
        "cliExecutionsStarted": samples.iter().map(|sample| sample.runs_started).sum::<u64>(),
        "stateReports": state_reports.count,
        "stateReportHandling": work_record(&state_reports),
        "stateSaves": work_record(&worked(|sample| &sample.state_saves)),
        "fileEvents": file_events.reduce(|all, more| all + more),
        "marks": marks,
    }))
}

/// `None` for no readings. Each is weighed by the seconds it covered.
fn spread(
    samples: &[&DebugSample],
    reading: &dyn Fn(&DebugSample) -> Option<f64>,
) -> Option<Value> {
    let readings: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| Some((reading(sample)?, sample.elapsed.as_secs_f64())))
        .collect();
    let values = || readings.iter().map(|(value, _)| *value);
    let seconds: f64 = readings.iter().map(|(_, seconds)| seconds).sum();
    let weighed: f64 = readings
        .iter()
        .map(|(value, seconds)| value * seconds)
        .sum();
    let least = values().reduce(f64::min)?;
    let most = values().reduce(f64::max)?;
    let mean = if seconds > 0.0 {
        weighed / seconds
    } else {
        least
    };
    Some(json!({ "least": least, "mean": mean, "most": most }))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use multishell_platform::resource_usage::MemoryPressure;

    use super::*;
    use crate::debug_tools::tests::{sample, thread_cpu_by_name};

    #[test]
    fn a_mean_weighs_each_reading_by_the_seconds_its_sample_covered() {
        let mut quick = sample(4);
        quick.app_cpu_percent = Some(90.0);
        quick.activity.disk_bytes_written = Some(1_000);
        let mut held = sample(5);
        held.elapsed = Duration::from_secs(3);
        held.app_cpu_percent = Some(10.0);
        held.activity.disk_bytes_written = Some(9_000);

        let summary = summary_record(&[&quick, &held]);

        assert_eq!(summary["sampleCount"], 2);
        assert_eq!(summary["firstSample"], 4);
        assert_eq!(summary["lastSample"], 5);
        assert_eq!(summary["seconds"], 4.0);
        assert_eq!(
            summary["appCPUPercent"],
            json!({ "least": 10.0, "mean": 30.0, "most": 90.0 })
        );
        assert_eq!(
            summary["diskBytesWrittenPerSecond"],
            json!({ "least": 1_000.0, "mean": 2_500.0, "most": 3_000.0 })
        );
    }

    #[test]
    fn counts_and_work_add_up_the_peaks_are_the_highest_and_marks_name_their_sample() {
        let mut first = sample(0);
        first.runs_started = 2;
        first.state_reports.add(Duration::from_millis(5), 0);
        first.state_saves.add(Duration::from_millis(9), 100);
        first.file_event_count = Some(3);
        first.peak_memory = Some(900);
        first.memory_pressure = Some(MemoryPressure::Warning);
        first.marks = vec!["click".to_owned(), "drag".to_owned()];
        first.thread_cpu = Some(thread_cpu_by_name(&[("main", 9), ("worker", 1)]));
        let mut second = sample(1);
        second.runs_started = 1;
        second.state_reports.add(Duration::from_millis(7), 0);
        second.file_event_count = Some(4);
        second.peak_memory = Some(800);
        second.memory_pressure = Some(MemoryPressure::Normal);

        let summary = summary_record(&[&first, &second]);

        assert_eq!(summary["cliExecutionsStarted"], 3);
        assert_eq!(summary["stateReports"], 2);
        assert_eq!(summary["stateReportHandling"]["totalMilliseconds"], 12.0);
        assert_eq!(summary["stateReportHandling"]["slowestMilliseconds"], 7.0);
        assert_eq!(summary["stateSaves"]["bytesWritten"], 100);
        assert_eq!(summary["fileEvents"], 7);
        assert_eq!(summary["peakMemory"], 900);
        assert_eq!(summary["memoryPressure"], "warning");
        assert_eq!(summary["threads"]["most"], 2.0);
        assert_eq!(
            summary["marks"],
            json!([
                { "sample": 0, "name": "click" },
                { "sample": 0, "name": "drag" },
            ])
        );
    }

    #[test]
    fn what_no_sample_had_a_reading_of_is_left_out() {
        let summary = summary_record(&[&sample(0)]);
        for missing in ["appMemory", "framesPerSecond", "fileEvents", "peakMemory"] {
            assert_eq!(summary.get(missing), None, "{missing}");
        }
        let empty = summary_record(&[]);
        assert_eq!(empty["sampleCount"], 0);
        assert_eq!(empty.get("firstSample"), None);
        assert_eq!(empty.get("childrenMemory"), None);
    }
}
