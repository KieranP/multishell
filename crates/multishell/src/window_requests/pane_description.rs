//! One pane as `panes show` prints it, which a state reported for it and its
//! find bar answer with too.

use std::time::{Duration, SystemTime};

use gpui::App;
use multishell_core::shared::id::SessionId;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::WorkerSummary;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id, wire_uuid};
use serde_json::{Value, json};
use uuid::Uuid;

use super::tab_descriptions::{find_description, pane_entry};
use super::{json_reply, main_window, no_window};
use crate::agents;
use crate::workspace_state::saved_workspace;

pub(super) fn show_pane(id: Uuid, cx: &mut App) -> ControlReply {
    let pane = SessionId::from_uuid(id);
    let open = main_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .and_then(|workspace| workspace.panes().read(cx).pane(pane).cloned());
    let find = open.and_then(|open| open.update(cx, |open, _| open.find_bar_report()));
    let (Some(workspace), Some(window)) = (
        saved_workspace(cx),
        main_window(cx).and_then(|handle| handle.read(cx).ok()),
    ) else {
        return no_window();
    };
    let Some(tab) = workspace.tab_owning(pane) else {
        return ControlReply::refused(ControlRefusal::NoPane { id });
    };
    let panes = window.panes().read(cx);
    let mut description = pane_entry(workspace, tab, pane, Some(panes), cx);
    description["tab"] = json!(wire_uuid::text(tab.id.uuid()));
    let worktree = tab.worktree_id.display().to_string();
    description["worktree"] = json!(control_id::worktree(&worktree));
    description["isFocused"] = json!(tab.focused_session_id == pane);
    let workers = panes.summary(pane, cx).map_or_else(Vec::new, |summary| {
        let since_summary = agents::since_summary(pane, cx).unwrap_or_default();
        worker_records(&summary.detail.workers, since_summary, SystemTime::now())
    });
    description["workers"] = json!(workers);
    if let Some(find) = find {
        description["find"] = find_description(&find);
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
