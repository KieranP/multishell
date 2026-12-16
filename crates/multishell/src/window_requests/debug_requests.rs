//! `multishell debug samples` and `debug memory`: the figures Debug Info
//! draws, as JSON. One the system would not give is left out, never zero.

use std::time::{Duration, UNIX_EPOCH};

use gpui::App;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::control::{ControlRefusal, ControlReply, wire_uuid};
use multishell_daemon::resource_usage::{MemoryPressure, ProcessUsage};
use serde_json::{Map, Value, json};

use super::{json_reply, no_window};
use crate::debug_tools::{
    AppPart, DebugSample, MemoryTable, ThreadCpu, ThreadGroup, are_debug_tools_on, memory_table,
    newest_samples,
};

pub(super) fn samples(last: usize, cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    json_reply(&newest_samples(last, cx).map(sample_record).collect())
}

pub(super) fn memory(cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    memory_table(cx).map_or_else(no_window, |table| json_reply(&memory_record(&table)))
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn pressure_word(pressure: MemoryPressure) -> &'static str {
    match pressure {
        MemoryPressure::Normal => "normal",
        MemoryPressure::Warning => "warning",
        MemoryPressure::Critical => "critical",
    }
}

fn part_word(part: AppPart) -> &'static str {
    match part {
        AppPart::Gpu => "gpu",
        AppPart::Heap => "heap",
        AppPart::FileTabs => "fileTabs",
        AppPart::LibrariesAndOther => "librariesAndOther",
    }
}

fn without_missing(record: Value) -> Value {
    match record {
        Value::Object(fields) => fields
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .collect::<Map<String, Value>>()
            .into(),
        other => other,
    }
}

fn sample_record(sample: &DebugSample) -> Value {
    let threads = sample.thread_cpu.as_ref();
    let percent_of = |group| threads.and_then(|threads| threads.percent_of(group));
    let taken_at = sample.taken_at.duration_since(UNIX_EPOCH);
    without_missing(json!({
        "sequence": sample.sequence,
        "takenAt": UtcTime::from_unix_seconds(taken_at.unwrap_or_default().as_secs()).iso_8601(),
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

fn memory_record(table: &MemoryTable) -> Value {
    let tabs: Vec<Value> = table
        .tabs
        .iter()
        .map(|tab| {
            without_missing(json!({
                "id": wire_uuid::text(tab.id.uuid()),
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
    use super::*;
    use crate::debug_tools::set_debug_tools_on;
    use crate::window_requests::MainWindow;

    #[test]
    fn samples_and_memory_are_refused_while_the_debug_tools_are_off() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);

        for reply in cx.update(|cx| [samples(1, cx), memory(cx)]) {
            assert_eq!(reply.refusal, Some(ControlRefusal::DebugToolsOff {}));
        }
    }

    #[test]
    fn a_sample_read_by_the_window_says_what_the_app_holds_and_the_table_adds_up() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (mut cx, window) = crate::workspace::tests::window_over(store);
        cx.update(|cx| {
            cx.set_global(MainWindow(window));
            set_debug_tools_on(true, cx);
        });
        cx.run_until_parked();
        window.update(&mut cx, |_, _, cx| cx.notify()).unwrap();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();

        let (told, table) = cx.update(|cx| (samples(5, cx), memory(cx)));
        cx.update(|cx| set_debug_tools_on(false, cx));

        let told: Value = serde_json::from_str(&told.output.unwrap()).unwrap();
        assert_eq!(told.as_array().unwrap().len(), 1);
        let sample = &told[0];
        assert_eq!(sample["sequence"], 0);
        assert!(sample["appMemory"].as_u64().unwrap() > 0);
        assert!(sample["appCPUPercent"].is_number());
        assert!(sample["framesPerSecond"].as_f64().unwrap() > 0.0);
        assert!(sample["threads"].as_u64().unwrap() > 0);
        assert_eq!(sample.get("fileEvents"), None);

        let table: Value = serde_json::from_str(&table.output.unwrap()).unwrap();
        assert_eq!(table["appMemory"], sample["appMemory"]);
        assert_eq!(table["tabs"], json!([]));
        let parts: u64 = table["appParts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["memory"].as_u64().unwrap())
            .sum();
        if parts > 0 {
            assert_eq!(table["appMemoryOutsideTerminals"], parts);
        }
    }
}
