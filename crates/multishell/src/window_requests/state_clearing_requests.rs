//! Clear Status from the command line: `clear-status` of a pane, a terminal
//! tab or a worktree, answered once the dots have gone.

use std::time::Duration;

use gpui::App;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlRefusal, ControlReply, WorktreeControlId};
use uuid::Uuid;

use super::pane_requests::reach_terminal_tab;
use super::pending_answer::PendingAnswer;
use super::worktree_requests::known_worktree;
use crate::agents::worktree_state;
use crate::workspace::workspace_window;
use crate::workspace_state::saved_workspace;

/// How long a reply waits for the daemon to take the dots away, so a listing
/// asked for next does not still show them.
const LONGEST_WAIT: Duration = Duration::from_secs(1);
const CHECK_INTERVAL: Duration = Duration::from_millis(10);

pub(super) fn clear_pane_state(id: Uuid, pending: PendingAnswer, cx: &mut App) {
    let pane = PaneId::from_uuid(id);
    let reached = saved_workspace(cx)
        .and_then(|workspace| workspace.tab_owning(pane))
        .map(|_| vec![pane])
        .ok_or(ControlRefusal::NoPane { id });
    clear_panes(reached, pending, cx);
}

pub(super) fn clear_tab_state(id: Uuid, pending: PendingAnswer, cx: &mut App) {
    let reached = reach_terminal_tab(id, cx).map(|tab| tab.session_ids());
    clear_panes(reached, pending, cx);
}

pub(super) fn clear_worktree_state(id: &WorktreeControlId, pending: PendingAnswer, cx: &mut App) {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return pending.refuse(refusal),
    };
    if let Some(handle) = workspace_window(cx) {
        let _closed = handle.update(cx, |workspace, _, cx| {
            workspace.clear_worktree_state(&worktree, cx);
        });
    }
    let panes = saved_workspace(cx)
        .map(|workspace| workspace.sessions_in(&worktree).map(|it| it.id).collect())
        .unwrap_or_default();
    answer_once_cleared(panes, Some(worktree), pending, cx);
}

fn clear_panes(reached: Result<Vec<PaneId>, ControlRefusal>, pending: PendingAnswer, cx: &mut App) {
    let panes = match reached {
        Ok(panes) => panes,
        Err(refusal) => return pending.refuse(refusal),
    };
    if let Some(workspace) = workspace_window(cx).and_then(|handle| handle.read(cx).ok()) {
        let open = workspace.panes().read(cx);
        open.clear_states(panes.iter().copied(), cx);
    }
    answer_once_cleared(panes, None, pending, cx);
}

/// `done` past the wait too: a shell still at work may have said so again.
fn answer_once_cleared(
    panes: Vec<PaneId>,
    worktree: Option<WorktreeId>,
    pending: PendingAnswer,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while waited < LONGEST_WAIT && cx.update(|cx| shows_a_state(&panes, worktree.as_ref(), cx))
        {
            cx.background_executor().timer(CHECK_INTERVAL).await;
            waited += CHECK_INTERVAL;
        }
        pending.answer(ControlReply::done());
    })
    .detach();
}

fn shows_a_state(panes: &[PaneId], worktree: Option<&WorktreeId>, cx: &App) -> bool {
    let has_pane_state = workspace_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .is_some_and(|workspace| {
            let open = workspace.panes().read(cx);
            open.states_of(panes.iter().copied()).next().is_some()
        });
    has_pane_state || worktree.is_some_and(|worktree| worktree_state(worktree, cx).is_some())
}

#[cfg(test)]
mod tests {
    use multishell_daemon::SessionState;
    use multishell_daemon::control::{ReportedState, control_id};

    use super::*;
    use crate::terminal::daemon_session_for_test::DaemonSession;
    use crate::window_requests::tests::{REPOSITORY, a_pane_in_each_worktree};

    #[test]
    fn a_status_is_cleared_by_its_pane_its_tab_or_its_worktree() {
        type Clear = fn(PaneId, PendingAnswer, &mut App);
        let clears: [(&str, Clear); 3] = [
            ("panes clear-status", |pane, pending, cx| {
                clear_pane_state(pane.uuid(), pending, cx);
            }),
            ("tabs clear-status", |pane, pending, cx| {
                let tab = saved_workspace(cx).unwrap().tab_owning(pane).unwrap().id;
                clear_tab_state(tab.uuid(), pending, cx);
            }),
            ("worktrees clear-status", |_, pending, cx| {
                let worktree = control_id::worktree(REPOSITORY);
                clear_worktree_state(&worktree, pending, cx);
            }),
        ];
        let mut opened = a_pane_in_each_worktree();
        opened.cx.executor().allow_parking();
        let session = DaemonSession::open();
        let (window, pane) = (opened.window, opened.in_view);
        window
            .update(&mut opened.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| session.show_in(pane, cx));
            })
            .unwrap();
        for (command, clear) in clears {
            session.report(ReportedState::Attention);
            assert!(session.comes_to(Some(SessionState::Waiting)), "{command}");
            let ask = serde_json::from_value(serde_json::json!(1)).unwrap();

            let pending = PendingAnswer::new(ask, session.client.clone());
            opened.cx.update(|cx| clear(pane, pending, cx));
            opened.cx.run_until_parked();

            assert!(session.comes_to(None), "{command}");
        }
    }
}
