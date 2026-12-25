//! `multishell debug samples`, its summary, `memory`, `git`, `mark` and `log`: the figures
//! Debug Info draws, as JSON. One the system would not give is left out, never zero.

mod summary;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::App;
use multishell_core::process_log::lines_logged_since;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::WorkTally;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use multishell_platform::resource_usage::{MemoryPressure, ProcessUsage};
use multishell_platform::signpost;
use serde_json::{Map, Value, json};

use super::{json_reply, no_window};
use crate::debug_info::{hide_debug_info, show_debug_info};
use crate::debug_tools::{
    AppPart, DebugSample, LoggedRun, MemoryTable, RunTally, ThreadCpu, ThreadGroup,
    are_debug_tools_on, mark_next_sample, memory_table, newest_runs, newest_samples,
};
use crate::workspace::workspace_window;
use summary::summary_record;

pub(super) fn samples(last: usize, cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    json_reply(&newest_samples(last, cx).map(sample_record).collect())
}

pub(super) fn summary(last: usize, cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    let samples: Vec<&DebugSample> = newest_samples(last, cx).collect();
    json_reply(&summary_record(&samples))
}

pub(super) fn memory(cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    memory_table(cx).map_or_else(no_window, |table| json_reply(&memory_record(&table)))
}

/// The newest `last`, oldest first, each with the sample it ended in.
pub(super) fn runs(last: usize, cx: &App) -> ControlReply {
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    json_reply(&newest_runs(last, cx).map(run_record).collect())
}

pub(super) fn show_info(is_shown: bool, cx: &mut App) -> ControlReply {
    if !is_shown {
        hide_debug_info(cx);
        return ControlReply::done();
    }
    if !are_debug_tools_on(cx) {
        return ControlReply::refused(ControlRefusal::DebugToolsOff {});
    }
    if workspace_window(cx).is_none() {
        return no_window();
    }
    show_debug_info(cx);
    ControlReply::done()
}

/// Says which sample has it, so `debug samples` lines it up with the figures
/// around it. Instruments is told whether the tools are on or off.
pub(super) fn mark(name: String, cx: &mut App) -> ControlReply {
    signpost(&name);
    json_reply(&json!({ "sample": mark_next_sample(name, cx) }))
}

pub(super) fn log(seconds: u64) -> ControlReply {
    let since = SystemTime::now().checked_sub(Duration::from_secs(seconds));
    let lines = lines_logged_since(since.unwrap_or(UNIX_EPOCH));
    json_reply(
        &lines
            .iter()
            .map(|line| {
                json!({
                    "sequence": line.sequence,
                    "timestamp": UtcTime::from_system_time(line.at).iso_8601(),
                    "eventMessage": line.text,
                })
            })
            .collect(),
    )
}

fn run_record(logged: &LoggedRun) -> Value {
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

fn work_record(tally: &WorkTally) -> Value {
    json!({
        "count": tally.count,
        "totalMilliseconds": milliseconds(tally.total_duration),
        "slowestMilliseconds": milliseconds(tally.slowest_duration),
        "bytesWritten": tally.bytes_written,
    })
}

pub(super) fn milliseconds(duration: Duration) -> f64 {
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
        AppPart::HeapInUse => "heapInUse",
        AppPart::FreedHeap => "freedHeap",
        AppPart::FileTabs => "fileTabs",
        AppPart::LibrariesAndOther => "librariesAndOther",
    }
}

pub(super) fn without_missing(record: Value) -> Value {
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

fn memory_record(table: &MemoryTable) -> Value {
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
    use crate::agents::{is_board_shown, set_board_shown};
    use crate::debug_tools::set_debug_tools_on;
    use crate::detail_cover::{DetailCover, shown_cover};

    #[test]
    fn samples_their_summary_memory_and_runs_are_refused_while_the_debug_tools_are_off() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);

        let replies = cx.update(|cx| [samples(1, cx), summary(60, cx), memory(cx), runs(1, cx)]);
        for reply in replies {
            assert_eq!(reply.refusal, Some(ControlRefusal::DebugToolsOff {}));
        }
    }

    #[test]
    fn a_mark_names_the_sample_it_lands_in_and_null_while_the_tools_are_off() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);
        let told = |cx: &mut App| -> Value {
            serde_json::from_str(&mark("click".to_owned(), cx).output.unwrap()).unwrap()
        };
        assert_eq!(cx.update(told), json!({ "sample": null }));
        cx.update(|cx| set_debug_tools_on(true, cx));
        assert_eq!(cx.update(told), json!({ "sample": 0 }));
        cx.update(|cx| set_debug_tools_on(false, cx));
    }

    #[test]
    fn an_error_the_app_logged_is_read_back_with_its_time() {
        crate::app::log_error("testing debug log", &"it was asked to");
        let told: Value = serde_json::from_str(&log(60).output.unwrap()).unwrap();
        let line = told
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["eventMessage"] == "testing debug log: it was asked to")
            .unwrap();
        assert!(line["timestamp"].as_str().unwrap().ends_with('Z'));
        assert!(line["sequence"].is_u64());
    }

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

    #[test]
    fn a_sample_read_by_the_window_says_what_the_app_holds_and_the_table_adds_up() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (mut cx, window) = crate::workspace::tests::window_over(store);
        cx.update(|cx| {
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

    #[test]
    fn debug_info_is_shown_over_the_panes_only_while_the_tools_are_on() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (mut cx, window) = crate::workspace::tests::window_over(store);
        let refusal = |reply: ControlReply| reply.refusal;

        cx.update(|cx| {
            assert_eq!(
                refusal(show_info(true, cx)),
                Some(ControlRefusal::DebugToolsOff {})
            );
            set_debug_tools_on(true, cx);
            for (is_shown, cover) in [(true, Some(DetailCover::DebugInfo)), (false, None)] {
                assert_eq!(refusal(show_info(is_shown, cx)), None);
                assert_eq!(shown_cover(cx), cover);
            }
            set_board_shown(true, cx);
            assert_eq!(refusal(show_info(false, cx)), None);
            assert!(is_board_shown(cx));
        });

        window
            .update(&mut cx, |_, window, _| window.remove_window())
            .unwrap();
        assert_eq!(
            refusal(cx.update(|cx| show_info(true, cx))),
            refusal(no_window())
        );
    }
}
