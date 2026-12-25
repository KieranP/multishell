//! `panes find`, a pane's find bar worked as its field and buttons are,
//! answered with the pane described once its scrollback has been read.

use std::time::Duration;

use gpui::{App, Entity};
use multishell_daemon::control::{ControlRefusal, FindBarAction};
use uuid::Uuid;

use super::file_tab_find_requests::{act_on_find_bar, refusal_to_find};
use super::pane_description::show_pane;
use super::pane_terminal_requests::in_live_pane;
use super::pending_answer::PendingAnswer;
use crate::find::HasFindBar;
use crate::terminal::TerminalPane;

/// How long a reply waits for the count to be the whole scrollback's, past
/// which it prints the count so far.
const LONGEST_COUNT: Duration = Duration::from_secs(2);
const CHECK_INTERVAL: Duration = Duration::from_millis(10);

pub(super) fn find_in_pane(id: Uuid, action: &FindBarAction, pending: PendingAnswer, cx: &mut App) {
    let pane = match find(id, action, cx) {
        Ok(pane) => pane,
        Err(refusal) => return pending.refuse(refusal),
    };
    cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while waited < LONGEST_COUNT && pane.read_with(cx, |pane, _| pane.is_searching()) {
            cx.background_executor().timer(CHECK_INTERVAL).await;
            waited += CHECK_INTERVAL;
        }
        drop(pane);
        let reply = cx.update(|cx| show_pane(id, cx));
        pending.answer(reply);
    })
    .detach();
}

fn find(
    id: Uuid,
    action: &FindBarAction,
    cx: &mut App,
) -> Result<Entity<TerminalPane>, ControlRefusal> {
    in_live_pane(id, cx, |pane, window, cx| {
        if let Some(refusal) = refusal_to_find(action, pane.find_bar_text(), id) {
            return Err(refusal);
        }
        act_on_find_bar(pane, action, window, cx);
        Ok(cx.entity())
    })
    .flatten()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::shared::cycle_direction::CycleDirection;
    use multishell_daemon::control::{DescribedPane, control_id};

    use serde_json::{Value, json};

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn a_find_needs_a_pane_whose_shell_has_started() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (cx, _window) = window_over(store);
        cx.run_until_parked();
        let pane = tab.focused_session_id.uuid();
        let missing = Uuid::from_u128(9);
        let refusal = |id| cx.update(|cx| find(id, &FindBarAction::Next {}, cx)).err();

        assert_eq!(
            refusal(missing),
            Some(ControlRefusal::NoPane { id: missing })
        );
        assert_eq!(
            refusal(pane),
            Some(ControlRefusal::PaneNotLive { id: pane })
        );
    }

    #[test]
    fn a_pane_is_shown_with_its_find_bar_only_while_one_is_up() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (mut cx, window) = window_over(store);
        cx.run_until_parked();
        let id = tab.focused_session_id;
        let shown = || -> Value {
            let reply = cx.update(|cx| show_pane(id.uuid(), cx));
            serde_json::from_str(&reply.output.unwrap()).unwrap()
        };
        let before = shown();
        assert_eq!(before["isFocused"], true);
        assert_eq!(before["workers"], json!([]));
        assert!(before.get("find").is_none());

        window
            .update(&mut cx, |workspace, window, cx| {
                let pane = workspace.panes().read(cx).pane(id).unwrap().clone();
                pane.update(cx, |pane, cx| {
                    pane.print_for_test("one one", cx);
                    pane.show_find_text("one", window, cx);
                    pane.step_find(CycleDirection::Next, cx);
                });
            })
            .unwrap();

        let reply = cx.update(|cx| show_pane(id.uuid(), cx));
        let after: Value = serde_json::from_str(&reply.output.unwrap()).unwrap();
        assert_eq!(
            after["find"],
            json!({ "text": "one", "total": 2, "selected": 0 })
        );
    }

    #[test]
    fn a_pane_shown_reads_back_as_what_the_helper_takes_from_it() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (cx, _window) = window_over(store);
        cx.run_until_parked();

        let reply = cx.update(|cx| show_pane(tab.focused_session_id.uuid(), cx));

        assert_eq!(
            serde_json::from_str::<DescribedPane>(&reply.output.unwrap()).unwrap(),
            DescribedPane {
                worktree: control_id::worktree(&tab.worktree_id),
                state: None,
                find: None,
            }
        );
    }
}
