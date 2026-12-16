//! `panes find`, a pane's find bar worked as its field and buttons are,
//! answered with the pane described once its scrollback has been read.

use std::time::Duration;

use gpui::{App, Entity};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::{ControlRefusal, ControlReply, FindBarAction};
use multishell_daemon::{Client, WindowAsk};
use uuid::Uuid;

use super::file_tab_find_requests::refusal_to_find;
use super::main_window;
use super::pane_description::show_pane;
use crate::terminal::TerminalPane;
use crate::workspace_state::saved_workspace;

/// How long a reply waits for the count to be the whole scrollback's, past
/// which it prints the count so far.
const LONGEST_COUNT: Duration = Duration::from_secs(2);
const CHECK_INTERVAL: Duration = Duration::from_millis(10);

pub(super) fn find_in_pane(
    id: Uuid,
    action: &FindBarAction,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let pane = match find(id, action, cx) {
        Ok(pane) => pane,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    cx.spawn(async move |cx| {
        let mut waited = Duration::ZERO;
        while waited < LONGEST_COUNT && pane.read_with(cx, |pane, _| pane.is_searching()) {
            cx.background_executor().timer(CHECK_INTERVAL).await;
            waited += CHECK_INTERVAL;
        }
        drop(pane);
        let reply = cx.update(|cx| show_pane(id, cx));
        client.answer_window_request(ask, reply);
    })
    .detach();
}

fn find(
    id: Uuid,
    action: &FindBarAction,
    cx: &mut App,
) -> Result<Entity<TerminalPane>, ControlRefusal> {
    let session = SessionId::from_uuid(id);
    saved_workspace(cx)
        .and_then(|workspace| workspace.tab_owning(session))
        .ok_or(ControlRefusal::NoPane { id })?;
    let handle = main_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    handle
        .update(cx, |workspace, window, cx| {
            let panes = workspace.panes().read(cx);
            let pane = panes
                .pane(session)
                .filter(|_| panes.has_shell(session, cx))
                .cloned()
                .ok_or(ControlRefusal::PaneNotLive { id })?;
            if let Some(refusal) = refusal_to_find(action, pane.read(cx).find_bar_text(), id) {
                return Err(refusal);
            }
            pane.update(cx, |pane, cx| match action {
                FindBarAction::Open { text } => pane.show_find_text(text, window, cx),
                FindBarAction::Next {} => pane.step_find(CycleDirection::Next, cx),
                FindBarAction::Previous {} => pane.step_find(CycleDirection::Previous, cx),
                FindBarAction::Close {} => pane.close_find_from_helper(window, cx),
            });
            Ok(pane)
        })
        .map_err(|_| ControlRefusal::NoWindow {})?
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Value, json};

    use super::*;
    use crate::window_requests::MainWindow;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn a_find_needs_a_pane_whose_shell_has_started() {
        let (_folder, mut store) = store_with_one_project();
        let repository = Path::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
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
        let repository = Path::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (mut cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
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
}
