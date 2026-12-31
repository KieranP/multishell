//! One pane as `panes show` prints it, which a state reported for it and its
//! find bar answer with too.

use std::time::{Duration, SystemTime};

use gpui::App;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::WorkerSummary;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id};
use serde_json::{Value, json};
use uuid::Uuid;

use super::tab_descriptions::{find_description, pane_entry};
use super::{json_reply, no_window, open_pane};
use crate::agents;
use crate::json_record::{with_fields, without_missing};
use crate::workspace::open_workspace;
use crate::workspace_state::saved_workspace;

pub(super) fn show_pane(id: Uuid, cx: &mut App) -> ControlReply {
    let pane = PaneId::from_uuid(id);
    let find =
        open_pane(pane, cx).and_then(|open| open.update(cx, |open, _| open.find_bar_report()));
    let (Some(workspace), Some(window)) = (saved_workspace(cx), open_workspace(cx)) else {
        return no_window();
    };
    let Some(tab) = workspace.tab_owning(pane) else {
        return ControlReply::refused(ControlRefusal::NoPane { id });
    };
    let panes = window.panes().read(cx);
    let workers = panes.summary(pane).map_or_else(Vec::new, |summary| {
        let since_summary = agents::since_summary(pane, cx).unwrap_or_default();
        worker_records(&summary.detail.workers, since_summary, SystemTime::now())
    });
    let added = json!({
        "tab": tab.id.to_string(),
        "worktree": control_id::worktree(&tab.worktree_id),
        "isFocused": tab.focused_session_id == pane,
        "workers": workers,
        "find": find.as_ref().map(find_description),
    });
    json_reply(&with_fields(
        pane_entry(workspace, tab, pane, Some(panes)),
        added,
    ))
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
            let started = worker
                .age
                .and_then(|age| now.checked_sub(age.saturating_add(since_summary)));
            without_missing(json!({
                "id": worker.id,
                "type": worker.kind,
                "name": worker.name,
                "description": worker.description,
                "parent": worker.parent,
                "startedAt": started.map(|it| UtcTime::from_system_time(it).iso_8601()),
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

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
}
