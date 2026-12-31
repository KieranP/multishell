//! `multishell debug`: the figures Debug Info draws, as JSON, where one the system would not give
//! is left out, never zero; the banners posted; and a state reported for a pane as its hook would.

pub(super) mod records;
mod summary;

use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{App, FutureExt};
use multishell_core::process_log::lines_logged_since;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::control::{ControlRefusal, ControlReply, SessionStateReport};
use multishell_platform::signpost;
use records::{memory_record, run_record, sample_record};
use serde_json::{Value, json};
use summary::summary_record;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::lookups::{invalid_value, named_pane, require_main_window};
use super::pane_description::show_pane;
use super::pending_answer::PendingAnswer;
use super::{json_reply, no_window, open_pane};
use crate::app::log_error;
use crate::debug_info::{hide_debug_info, show_debug_info};
use crate::debug_tools::{
    DebugSample, are_debug_tools_on, mark_next_sample, memory_table, newest_runs, newest_samples,
};
use crate::notifications;
use crate::terminal::TerminalPaneEvent;

/// Names this launch of the app, which the numbers of the samples and the log's lines count from.
static THIS_RUN: LazyLock<Uuid> = LazyLock::new(Uuid::new_v4);

/// How long a report's reply waits for the pane's summary to show it; a
/// report of the state the pane already has changes nothing to wait for.
const SUMMARY_WAIT: Duration = Duration::from_secs(1);

/// So one who follows the records can tell an app started again, whose numbers begin again.
fn numbered_reply(records: &Value) -> ControlReply {
    ControlReply {
        run: Some(*THIS_RUN),
        ..json_reply(records)
    }
}

fn require_debug_tools(cx: &App) -> Result<(), ControlRefusal> {
    are_debug_tools_on(cx)
        .then_some(())
        .ok_or(ControlRefusal::DebugToolsOff {})
}

pub(super) fn samples(last: usize, cx: &App) -> Result<ControlReply, ControlRefusal> {
    require_debug_tools(cx)?;
    Ok(numbered_reply(
        &newest_samples(last, cx).map(sample_record).collect(),
    ))
}

pub(super) fn summary(last: usize, cx: &App) -> Result<ControlReply, ControlRefusal> {
    require_debug_tools(cx)?;
    let samples: Vec<&DebugSample> = newest_samples(last, cx).collect();
    Ok(json_reply(&summary_record(&samples)))
}

pub(super) fn memory(cx: &App) -> Result<ControlReply, ControlRefusal> {
    require_debug_tools(cx)?;
    let table = memory_table(cx).ok_or(ControlRefusal::NoWindow {})?;
    Ok(json_reply(&memory_record(&table)))
}

/// The newest `last`, oldest first, each with the sample it ended in.
pub(super) fn runs(last: usize, cx: &App) -> Result<ControlReply, ControlRefusal> {
    require_debug_tools(cx)?;
    Ok(json_reply(&newest_runs(last, cx).map(run_record).collect()))
}

pub(super) fn show_info(is_shown: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    if !is_shown {
        hide_debug_info(cx);
        return Ok(());
    }
    require_debug_tools(cx)?;
    require_main_window(cx)?;
    show_debug_info(cx);
    Ok(())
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
    numbered_reply(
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

pub(super) fn debug_notifications(cx: &App) -> ControlReply {
    match notifications::debug_record(cx) {
        Some(record) => json_reply(&record),
        None => no_window(),
    }
}

/// Sent to the pane's own daemon, which takes it as the hook's, then the
/// pane as `panes show` describes it.
pub(super) fn report_pane_state(report: SessionStateReport, pending: PendingAnswer, cx: &mut App) {
    let sent = pane_named_by(&report, cx).and_then(|pane| {
        open_pane(pane, cx)
            .and_then(|open| {
                let sending = open.read(cx).report_state(report)?;
                Some((pane, open, sending))
            })
            .ok_or(ControlRefusal::PaneNotLive { id: pane.uuid() })
    });
    let (pane, open, sending) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return pending.refuse(refusal),
    };
    let (changed, summary_changed) = oneshot::channel();
    let mut changed = Some(changed);
    let watching = cx.subscribe(&open, move |_, event, _| {
        if matches!(event, TerminalPaneEvent::Changed(_))
            && let Some(changed) = changed.take()
        {
            changed.send(()).ok();
        }
    });
    pending.answer_with(cx, async move |cx| {
        // A daemon that lost the session since has no shell to give it to.
        sending.await.map_err(|error| {
            log_error("sending a pane's state", &error);
            ControlRefusal::PaneNotLive { id: pane.uuid() }
        })?;
        // The summary that carries the state comes apart from the report's answer.
        let waited = summary_changed.with_timeout(SUMMARY_WAIT, cx.background_executor());
        waited.await.ok();
        drop(watching);
        Ok(cx.update(|cx| show_pane(pane.uuid(), cx)))
    });
}

fn pane_named_by(report: &SessionStateReport, cx: &App) -> Result<PaneId, ControlRefusal> {
    let Some(id) = report.pane else {
        return Err(invalid_value("session", ""));
    };
    named_pane(id, cx)
}

#[cfg(test)]
mod tests {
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
            assert_eq!(reply.err(), Some(ControlRefusal::DebugToolsOff {}));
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
        log_error("testing debug log", &"it was asked to");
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
    fn samples_and_the_log_name_the_launch_their_numbers_count_from() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);

        let (told, told_later) = cx.update(|cx| {
            set_debug_tools_on(true, cx);
            let told = samples(1, cx);
            set_debug_tools_on(false, cx);
            set_debug_tools_on(true, cx);
            let told_later = samples(1, cx);
            set_debug_tools_on(false, cx);
            (told.unwrap(), told_later.unwrap())
        });

        assert!(told.run.is_some());
        assert_eq!([told_later.run, log(60).run], [told.run; 2]);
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

        let (told, table) = cx.update(|cx| (samples(5, cx).unwrap(), memory(cx).unwrap()));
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

        cx.update(|cx| {
            assert_eq!(show_info(true, cx), Err(ControlRefusal::DebugToolsOff {}));
            set_debug_tools_on(true, cx);
            for (is_shown, cover) in [(true, Some(DetailCover::DebugInfo)), (false, None)] {
                assert_eq!(show_info(is_shown, cx), Ok(()));
                assert_eq!(shown_cover(cx), cover);
            }
            set_board_shown(true, cx);
            assert_eq!(show_info(false, cx), Ok(()));
            assert!(is_board_shown(cx));
        });

        window
            .update(&mut cx, |_, window, _| window.remove_window())
            .unwrap();
        assert_eq!(
            cx.update(|cx| show_info(true, cx)),
            Err(ControlRefusal::NoWindow {})
        );
    }
}
