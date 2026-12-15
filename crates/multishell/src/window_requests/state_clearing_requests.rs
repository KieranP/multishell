//! Clear Status from the command line: `clear-status` of a pane, a terminal
//! tab or a worktree, answered once the dots have gone.

use std::time::Duration;

use gpui::App;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use multishell_daemon::{Client, WindowAsk};
use uuid::Uuid;

use super::pane_requests::reach_terminal_tab;
use super::{known_worktree, main_window};
use crate::agents::worktree_state;
use crate::workspace_state::saved_workspace;

/// How long a reply waits for the daemon to take the dots away, so a listing
/// asked for next does not still show them.
const LONGEST_WAIT: Duration = Duration::from_secs(1);
const CHECK_INTERVAL: Duration = Duration::from_millis(10);

pub(super) fn clear_pane_state(id: Uuid, ask: WindowAsk, client: Client, cx: &mut App) {
    let pane = SessionId::from_uuid(id);
    let reached = saved_workspace(cx)
        .and_then(|workspace| workspace.tab_owning(pane))
        .map(|_| vec![pane])
        .ok_or(ControlRefusal::NoPane { id });
    clear_panes(reached, ask, client, cx);
}

pub(super) fn clear_tab_state(id: Uuid, ask: WindowAsk, client: Client, cx: &mut App) {
    let reached = reach_terminal_tab(id, cx).map(|tab| tab.session_ids());
    clear_panes(reached, ask, client, cx);
}

pub(super) fn clear_worktree_state(id: &str, ask: WindowAsk, client: Client, cx: &mut App) {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    if let Some(handle) = main_window(cx) {
        let _closed = handle.update(cx, |workspace, _, cx| {
            workspace.clear_worktree_state(&worktree, cx);
        });
    }
    let panes = saved_workspace(cx)
        .map(|workspace| workspace.sessions_in(&worktree).map(|it| it.id).collect())
        .unwrap_or_default();
    answer_once_cleared(panes, Some(worktree), ask, client, cx);
}

fn clear_panes(
    reached: Result<Vec<SessionId>, ControlRefusal>,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let panes = match reached {
        Ok(panes) => panes,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    if let Some(workspace) = main_window(cx).and_then(|handle| handle.read(cx).ok()) {
        let open = workspace.panes().read(cx);
        open.clear_states(panes.iter().copied(), cx);
    }
    answer_once_cleared(panes, None, ask, client, cx);
}

/// `done` past the wait too: a shell still at work may have said so again.
fn answer_once_cleared(
    panes: Vec<SessionId>,
    worktree: Option<WorktreeId>,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while waited < LONGEST_WAIT && cx.update(|cx| shows_a_state(&panes, worktree.as_ref(), cx))
        {
            cx.background_executor().timer(CHECK_INTERVAL).await;
            waited += CHECK_INTERVAL;
        }
        client.answer_window_request(ask, ControlReply::done());
    })
    .detach();
}

fn shows_a_state(panes: &[SessionId], worktree: Option<&WorktreeId>, cx: &App) -> bool {
    let has_pane_state = main_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .is_some_and(|workspace| {
            let open = workspace.panes().read(cx);
            open.states_of(panes.iter().copied(), cx).next().is_some()
        });
    has_pane_state || worktree.is_some_and(|worktree| worktree_state(worktree, cx).is_some())
}
