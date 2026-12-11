//! The helper's requests about agents: the board as drawn, showing and hiding
//! it, the banners posted, and a state reported for a pane as its hook would.

use std::time::{Duration, SystemTime};

use gpui::{App, FutureExt};
use multishell_core::shared::id::SessionId;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, SessionStateReport, control_id, wire_uuid,
};
use multishell_daemon::{Client, WindowAsk, WorkerSummary};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{json_reply, main_window, no_window};
use crate::agents::{self, agent_at_prompt, out_count};
use crate::app::log_error;
use crate::notifications;
use crate::tabs::pane_title;
use crate::terminal::TerminalPaneEvent;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::state_word;

/// How long a report's reply waits for the pane's summary to show it; a
/// report of the state the pane already has changes nothing to wait for.
const SUMMARY_WAIT: Duration = Duration::from_secs(1);

pub(super) fn list_board(cx: &App) -> ControlReply {
    let Some(board) = main_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map(|workspace| workspace.agent_board(cx))
    else {
        return no_window();
    };
    let workspace = saved_workspace(cx);
    let columns: Vec<Value> = board
        .columns
        .iter()
        .map(|column| {
            let cards: Vec<Value> = column
                .cards
                .iter()
                .map(|card| {
                    let mut entry = json!({
                        "pane": wire_uuid::text(card.pane.uuid()),
                        "tab": wire_uuid::text(card.tab.uuid()),
                        "worktree": control_id::worktree(&card.worktree.display().to_string()),
                        "title": card.title,
                        "isAction": card.is_action,
                        "projectName": card.project_name,
                        "worktreeName": card.worktree_name,
                        "workerCount": out_count(&card.workers),
                    });
                    if let Some(agent) = &card.agent {
                        entry["agent"] = json!(agent);
                    }
                    if let Some(project) = workspace
                        .and_then(|workspace| workspace.worktree(&card.worktree))
                        .map(|worktree| worktree.project_id.display().to_string())
                    {
                        entry["project"] = json!(control_id::project(&project));
                    }
                    if let Some(state) = card.state {
                        entry["state"] = json!(state_word(state));
                    }
                    entry
                })
                .collect();
            json!({ "lane": column.lane.word(), "cards": cards })
        })
        .collect();
    let shows_all_terminals = workspace.is_some_and(|it| it.shows_all_terminals);
    json_reply(&json!({ "showsAllTerminals": shows_all_terminals, "columns": columns }))
}

pub(super) fn show_board(is_shown: bool, cx: &mut App) -> ControlReply {
    if main_window(cx).is_none() {
        return no_window();
    }
    agents::set_board_shown(is_shown, cx);
    ControlReply::done()
}

pub(super) fn show_all_terminals(is_shown: bool, cx: &mut App) -> ControlReply {
    if main_window(cx).is_none() {
        return no_window();
    }
    change(cx, |store| store.set_shows_all_terminals(is_shown));
    ControlReply::done()
}

pub(super) fn debug_notifications(cx: &App) -> ControlReply {
    match notifications::debug_record(cx) {
        Some(record) => json_reply(&record),
        None => no_window(),
    }
}

/// Sent to the pane's own daemon, which takes it as the hook's, then the
/// pane as `panes show` describes it.
pub(super) fn report_pane_state(
    report: SessionStateReport,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let sent = reportable_pane(report.session, cx).and_then(|pane| {
        let open = main_window(cx)
            .and_then(|handle| handle.read(cx).ok())
            .and_then(|workspace| workspace.panes().read(cx).pane(pane).cloned());
        open.and_then(|open| {
            let sending = open.read(cx).report_state(report)?;
            Some((pane, open, sending))
        })
        .ok_or(ControlRefusal::PaneNotLive { id: pane.uuid() })
    });
    let (pane, open, sending) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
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
    cx.spawn(async move |cx| {
        let reply = match sending.await {
            Ok(()) => {
                // The summary that carries the state comes apart from the report's answer.
                let waited = summary_changed.with_timeout(SUMMARY_WAIT, cx.background_executor());
                waited.await.ok();
                drop(watching);
                cx.update(|cx| pane_description(pane, cx))
            }
            // A daemon that lost the session since has no shell to give it to.
            Err(error) => {
                log_error("sending a pane's state", &error);
                ControlReply::refused(ControlRefusal::PaneNotLive { id: pane.uuid() })
            }
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

fn reportable_pane(session: Option<uuid::Uuid>, cx: &App) -> Result<SessionId, ControlRefusal> {
    let Some(id) = session else {
        return Err(ControlRefusal::InvalidValue {
            key: "session".to_owned(),
            value: String::new(),
        });
    };
    let pane = SessionId::from_uuid(id);
    match saved_workspace(cx).and_then(|workspace| workspace.tab_owning(pane)) {
        Some(_) => Ok(pane),
        None => Err(ControlRefusal::NoPane { id }),
    }
}

fn pane_description(pane: SessionId, cx: &App) -> ControlReply {
    let (Some(workspace), Some(window)) = (
        saved_workspace(cx),
        main_window(cx).and_then(|handle| handle.read(cx).ok()),
    ) else {
        return no_window();
    };
    let Some(tab) = workspace.tab_owning(pane) else {
        return ControlReply::refused(ControlRefusal::NoPane { id: pane.uuid() });
    };
    let panes = window.panes().read(cx);
    let session = workspace.session(pane);
    let summary = panes.summary(pane, cx);
    let mut description = json!({
        "id": wire_uuid::text(pane.uuid()),
        "tab": wire_uuid::text(tab.id.uuid()),
        "worktree": control_id::worktree(&tab.worktree_id.display().to_string()),
        "title": pane_title(tab, session.map(|it| it.title.as_str()), summary),
        "isLive": panes.pane(pane).is_some(),
        "isFocused": tab.focused_session_id == pane,
        "workers": summary.map_or_else(Vec::new, |summary| {
            let since_summary = agents::since_summary(pane, cx).unwrap_or_default();
            worker_records(&summary.detail.workers, since_summary, SystemTime::now())
        }),
    });
    if let Some(agent) = agent_at_prompt(summary, session) {
        description["agent"] = json!(agent);
    }
    if let Some(state) = summary.and_then(|summary| summary.state) {
        description["state"] = json!(state_word(state));
    }
    json_reply(&description)
}

/// In the order the summary holds them; a worker's start is its age back from
/// when the summary came, `since_summary` before `now`.
fn worker_records(
    workers: &[WorkerSummary],
    since_summary: Duration,
    now: SystemTime,
) -> Vec<Value> {
    workers
        .iter()
        .map(|worker| {
            let mut record = json!({ "id": worker.id });
            let texts = [
                ("type", &worker.kind),
                ("name", &worker.name),
                ("description", &worker.description),
                ("parent", &worker.parent),
            ];
            for (key, text) in texts {
                if let Some(text) = text {
                    record[key] = json!(text);
                }
            }
            let started = worker
                .age
                .and_then(|age| now.checked_sub(age.saturating_add(since_summary)));
            if let Some(started) = started {
                record["startedAt"] = json!(UtcTime::from_system_time(started).iso_8601());
            }
            record
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::agents::BoardLane;

    #[test]
    fn a_worker_record_names_what_the_agent_gave_and_when_it_started() {
        let worker = WorkerSummary {
            id: "toolu_1".to_owned(),
            kind: Some("Explore".to_owned()),
            name: None,
            description: Some("Find the parser".to_owned()),
            parent: None,
            age: Some(Duration::from_secs(65)),
            occurrences: 1,
            is_shell: false,
            has_failed: false,
        };
        let now = UNIX_EPOCH + Duration::from_secs(1_765_445_465);
        assert_eq!(
            worker_records(std::slice::from_ref(&worker), Duration::ZERO, now),
            [json!({
                "id": "toolu_1",
                "type": "Explore",
                "description": "Find the parser",
                "startedAt": "2025-12-11T09:30:00Z",
            })]
        );
    }

    #[test]
    fn a_workers_start_counts_back_from_when_its_summary_came_not_from_now() {
        let worker = WorkerSummary {
            id: "toolu_1".to_owned(),
            kind: None,
            name: None,
            description: None,
            parent: None,
            age: Some(Duration::from_secs(65)),
            occurrences: 1,
            is_shell: false,
            has_failed: false,
        };
        let now = UNIX_EPOCH + Duration::from_secs(1_765_445_495);
        let records = worker_records(&[worker], Duration::from_secs(30), now);
        assert_eq!(records[0]["startedAt"], json!("2025-12-11T09:30:00Z"));
    }

    #[test]
    fn a_lane_is_spelled_as_the_swift_board_list_spelled_it() {
        let words: Vec<&str> = BoardLane::ALL.iter().map(|lane| lane.word()).collect();
        assert_eq!(words, ["waiting", "working", "done", "idle"]);
    }
}
