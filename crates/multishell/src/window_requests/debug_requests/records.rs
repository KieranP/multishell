//! The figures of a run, a sample and the memory table as `multishell debug` prints them.

use std::time::Duration;

use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::WorkTally;
use multishell_platform::resource_usage::{MemoryPressure, ProcessUsage};
use serde_json::{Map, Value, json};

use crate::debug_tools::{
    AppPart, DebugSample, LoggedRun, MemoryTable, RunTally, ThreadCpu, ThreadGroup,
};
use crate::json_record::without_missing;

pub(super) fn run_record(logged: &LoggedRun) -> Value {
    let LoggedRun { sample, host, run } = logged;
    without_missing(json!({
        "sample": sample,
        "host": host,
        "command": run.command,
        "directory": run.directory,
        "milliseconds": milliseconds(run.duration),
        "peakMemory": run.exit_usage.and_then(|usage| usage.peak_footprint),
    }))
}

fn tally_record(tally: &RunTally) -> Value {
    without_missing(json!({
        "runs": tally.run_count,
        "totalMilliseconds": milliseconds(tally.total_duration),
        "slowestMilliseconds": milliseconds(tally.slowest_duration),
        "peakMemory": tally.peak_memory,
    }))
}

pub(super) fn work_record(tally: &WorkTally) -> Value {
    json!({
        "count": tally.count,
        "totalMilliseconds": milliseconds(tally.total_duration),
        "slowestMilliseconds": milliseconds(tally.slowest_duration),
        "bytesWritten": tally.bytes_written,
    })
}

pub(in crate::window_requests) fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

pub(super) fn pressure_word(pressure: MemoryPressure) -> &'static str {
    match pressure {
        MemoryPressure::Normal => "normal",
        MemoryPressure::Warning => "warning",
        MemoryPressure::Critical => "critical",
    }
}

fn part_word(part: AppPart) -> &'static str {
    match part {
        AppPart::Gpu => "gpu",
        AppPart::HeapInUse => "heapInUse",
        AppPart::FreedHeap => "freedHeap",
        AppPart::FileTabs => "fileTabs",
        AppPart::LibrariesAndOther => "librariesAndOther",
    }
}

pub(super) fn sample_record(sample: &DebugSample) -> Value {
    let threads = sample.thread_cpu.as_ref();
    let percent_of = |group| threads.and_then(|threads| threads.percent_of(group));
    let runs: Map<String, Value> = sample
        .runs
        .iter()
        .map(|(command, tally)| (command.clone(), tally_record(tally)))
        .collect();
    without_missing(json!({
        "sequence": sample.sequence,
        "takenAt": UtcTime::from_system_time(sample.taken_at).iso_8601(),
        "elapsedMilliseconds": milliseconds(sample.elapsed),
        "framesPerSecond": sample.frame_rate.frames_per_second,
        "longestFrameMilliseconds": sample.frame_rate.longest_frame.map(milliseconds),
        "appCPUPercent": sample.app_cpu_percent,
        "childrenCPUPercent": sample.children_cpu_percent,
        "mainThreadCPUPercent": percent_of(ThreadGroup::Main),
        "terminalThreadsCPUPercent": percent_of(ThreadGroup::Terminals),
        "appMemory": sample.app_memory,
        "terminalMemory": sample.terminal_memory,
        "childrenMemory": sample.children_memory,
        "peakMemory": sample.peak_memory,
        "diskBytesRead": sample.activity.disk_bytes_read,
        "diskBytesWritten": sample.activity.disk_bytes_written,
        "interruptWakeups": sample.activity.interrupt_wakeups,
        "packageIdleWakeups": sample.activity.package_idle_wakeups,
        "threads": threads.map(ThreadCpu::thread_count),
        "openDescriptors": sample.open_file_count,
        "memoryPressure": sample.memory_pressure.map(pressure_word),
        "fileEvents": sample.file_event_count,
        "cliExecutionsStarted": sample.runs_started,
        "cliExecutionsRunning": sample.runs_under_way,
        "cliExecutions": runs,
        "stateReports": sample.state_reports.count,
        "stateReportHandling": work_record(&sample.state_reports),
        "stateSaves": work_record(&sample.state_saves),
        "marks": sample.marks,
    }))
}

fn process_records(processes: &[ProcessUsage]) -> Value {
    processes
        .iter()
        .map(|process| {
            json!({
                "pid": process.pid,
                "parentPID": process.parent,
                "name": process.name,
                "footprint": process.footprint,
            })
        })
        .collect()
}

pub(super) fn memory_record(table: &MemoryTable) -> Value {
    let tabs: Vec<Value> = table
        .tabs
        .iter()
        .map(|tab| {
            without_missing(json!({
                "id": tab.id.to_string(),
                "title": tab.title,
                "location": tab.location,
                "terminalMemory": tab.terminal_memory,
                "totalMemory": tab.total_memory(),
                "processes": process_records(&tab.processes),
            }))
        })
        .collect();
    let parts: Vec<Value> = table
        .app_parts()
        .into_iter()
        .map(|(part, memory)| json!({ "part": part_word(part), "memory": memory }))
        .collect();
    without_missing(json!({
        "appMemory": table.app_memory,
        "appMemoryOutsideTerminals": table.app_memory_outside_terminals(),
        "appParts": parts,
        "totalMemory": table.total_memory(),
        "tabs": tabs,
        "fileTabs": {
            "count": table.file_tabs.tab_count,
            "contentMemory": table.file_tabs.content_memory,
        },
        "otherProcesses": process_records(&table.unattributed),
    }))
}

#[cfg(test)]
mod tests {
    use multishell_subprocess::run_recording::ProgramRun;

    use super::*;

    #[test]
    fn a_run_is_told_with_its_sample_host_and_peak_and_without_those_it_lacks() {
        let run = ProgramRun {
            command: "git fetch".to_owned(),
            directory: "/repo".to_owned(),
            duration: Duration::from_millis(250),
            exit_usage: None,
        };
        let here = LoggedRun {
            sample: 4,
            host: None,
            run: run.clone(),
        };
        assert_eq!(
            run_record(&here),
            json!({
                "sample": 4,
                "command": "git fetch",
                "directory": "/repo",
                "milliseconds": 250.0,
            })
        );
        let there = LoggedRun {
            sample: 4,
            host: Some("build-box".to_owned()),
            run,
        };
        assert_eq!(run_record(&there)["host"], "build-box");
    }
}
