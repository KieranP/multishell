//! The helper's requests about agents: the board as drawn, showing and hiding
//! it, the banners posted, and a state reported for a pane as its hook would.

use std::time::Duration;

use gpui::{App, FutureExt};
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, SessionStateReport, control_id, wire_uuid,
};
use multishell_daemon::{Client, WindowAsk};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::pane_description::show_pane;
use super::{json_reply, main_window, no_window};
use crate::agents::{self, out_count};
use crate::app::log_error;
use crate::notifications;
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
                cx.update(|cx| show_pane(pane.uuid(), cx))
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

#[cfg(test)]
mod tests {
    use crate::agents::BoardLane;

    #[test]
    fn a_lane_is_spelled_as_the_swift_board_list_spelled_it() {
        let words: Vec<&str> = BoardLane::ALL.iter().map(|lane| lane.word()).collect();
        assert_eq!(words, ["waiting", "working", "done", "idle"]);
    }
}
