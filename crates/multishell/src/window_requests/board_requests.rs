//! The helper's requests about the board of agents: as drawn, and showing and hiding it.

use gpui::App;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id};
use serde_json::{Value, json};

use super::lookups::require_main_window;
use super::{json_reply, no_window};
use crate::agents::{self, out_count};
use crate::json_record::without_missing;
use crate::workspace::open_workspace;
use crate::workspace_state::{change, saved_workspace};

pub(super) fn list_board(cx: &App) -> ControlReply {
    let Some(board) = open_workspace(cx).map(|workspace| workspace.agent_board(cx)) else {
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
                    let project = workspace
                        .and_then(|workspace| workspace.worktree(&card.worktree))
                        .map(|worktree| control_id::project(&worktree.project_id));
                    without_missing(json!({
                        "pane": card.pane.to_string(),
                        "tab": card.tab.to_string(),
                        "worktree": control_id::worktree(&card.worktree),
                        "title": card.title,
                        "isAction": card.is_action,
                        "projectName": card.project_name,
                        "worktreeName": card.worktree_name,
                        "workerCount": out_count(&card.workers),
                        "agent": card.agent,
                        "project": project,
                        "state": card.state.map(|state| state.word()),
                    }))
                })
                .collect();
            json!({ "lane": column.lane.word(), "cards": cards })
        })
        .collect();
    json_reply(&json!({ "showsAllTerminals": board.shows_all_terminals, "columns": columns }))
}

pub(super) fn show_board(is_shown: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    require_main_window(cx)?;
    agents::set_board_shown(is_shown, cx);
    Ok(())
}

pub(super) fn show_all_terminals(is_shown: bool, cx: &mut App) -> Result<(), ControlRefusal> {
    require_main_window(cx)?;
    change(cx, |store| store.set_shows_all_terminals(is_shown));
    Ok(())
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
