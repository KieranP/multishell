//! The helper's requests about agents: the board as drawn, showing and hiding
//! it, the banners posted, and a state reported for a pane as its hook would.

use std::time::Duration;

use gpui::{App, FutureExt};
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlRefusal, ControlReply, SessionStateReport, control_id};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::pane_description::show_pane;
use super::pending_answer::PendingAnswer;
use super::{json_reply, no_window, open_pane};
use crate::agents::{self, out_count};
use crate::app::log_error;
use crate::notifications;
use crate::terminal::TerminalPaneEvent;
use crate::workspace::workspace_window;
use crate::workspace_state::{change, saved_workspace};

/// How long a report's reply waits for the pane's summary to show it; a
/// report of the state the pane already has changes nothing to wait for.
const SUMMARY_WAIT: Duration = Duration::from_secs(1);

pub(super) fn list_board(cx: &App) -> ControlReply {
    let Some(board) = workspace_window(cx)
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
                        "pane": card.pane.to_string(),
                        "tab": card.tab.to_string(),
                        "worktree": control_id::worktree(&card.worktree),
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
                        .map(|worktree| &worktree.project_id)
                    {
                        entry["project"] = json!(control_id::project(project));
                    }
                    if let Some(state) = card.state {
                        entry["state"] = json!(state.word());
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
    if workspace_window(cx).is_none() {
        return no_window();
    }
    agents::set_board_shown(is_shown, cx);
    ControlReply::done()
}

pub(super) fn show_all_terminals(is_shown: bool, cx: &mut App) -> ControlReply {
    if workspace_window(cx).is_none() {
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
pub(super) fn report_pane_state(report: SessionStateReport, pending: PendingAnswer, cx: &mut App) {
    let sent = reportable_pane(report.session, cx).and_then(|pane| {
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
    cx.spawn(async move |cx| {
        let reply = match sending.await {
            Ok(()) => {
                // The summary that carries the state comes apart from the report's answer.
                let waited = summary_changed.with_timeout(SUMMARY_WAIT, cx.background_executor());
                waited.await.ok();
                drop(watching);
                cx.update(|cx| show_pane(pane.uuid(), cx))
            }
            // A daemon that lost the session since has no shell to give it to.
            Err(error) => {
                log_error("sending a pane's state", &error);
                ControlReply::refused(ControlRefusal::PaneNotLive { id: pane.uuid() })
            }
        };
        pending.answer(reply);
    })
    .detach();
}

fn reportable_pane(session: Option<uuid::Uuid>, cx: &App) -> Result<PaneId, ControlRefusal> {
    let Some(id) = session else {
        return Err(ControlRefusal::InvalidValue {
            key: "session".to_owned(),
            value: String::new(),
        });
    };
    let pane = PaneId::from_uuid(id);
    match saved_workspace(cx).and_then(|workspace| workspace.tab_owning(pane)) {
        Some(_) => Ok(pane),
        None => Err(ControlRefusal::NoPane { id }),
    }
}

#[cfg(test)]
mod tests {
    use multishell_daemon::{SessionState, SessionSummary, StateDetail, WorkerSummary};

    use super::*;
    use crate::agents::BoardLane;
    use crate::window_requests::tests::{REPOSITORY, a_pane_in_each_worktree};

    #[test]
    fn the_lanes_are_spelled_waiting_working_done_and_idle() {
        let words: Vec<&str> = BoardLane::ALL.iter().map(|lane| lane.word()).collect();
        assert_eq!(words, ["waiting", "working", "done", "idle"]);
    }

    fn worker(occurrences: u32, has_failed: bool) -> WorkerSummary {
        WorkerSummary {
            id: format!("worker-{occurrences}"),
            kind: None,
            name: None,
            description: None,
            parent: None,
            age: None,
            occurrences,
            is_shell: false,
            has_failed,
        }
    }

    #[test]
    fn a_card_names_its_pane_and_places_and_counts_workers_sharing_a_place_but_none_that_failed() {
        let mut opened = a_pane_in_each_worktree();
        let pane = opened.in_view;
        let summary = SessionSummary {
            title: Some("Fixing the build".to_owned()),
            agent: Some("claude".to_owned()),
            state: Some(SessionState::Running),
            detail: StateDetail {
                workers: vec![worker(1, false), worker(70, false), worker(2, true)],
                ..StateDetail::default()
            },
            ..SessionSummary::default()
        };
        opened.start_a_shell_in(pane, &summary);

        let (listed, tab) = opened.cx.update(|cx| {
            let tab = saved_workspace(cx).unwrap().tab_owning(pane).unwrap().id;
            (list_board(cx).output.unwrap(), tab)
        });

        let listed: Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(listed["showsAllTerminals"], false);
        let columns = listed["columns"].as_array().unwrap();
        let of = |lane: &str| columns.iter().find(|it| it["lane"] == lane).unwrap();
        assert_eq!(of("waiting")["cards"], json!([]));
        assert_eq!(
            of("working")["cards"],
            json!([{
                "pane": pane.to_string(),
                "tab": tab.to_string(),
                "worktree": control_id::worktree(REPOSITORY),
                "project": control_id::project(REPOSITORY),
                "title": "Fixing the build",
                "agent": "claude",
                "state": "running",
                "isAction": false,
                "projectName": "demo",
                "worktreeName": "main",
                "workerCount": 71,
            }])
        );
    }
}
