//! `tabs open` and `panes split` answer once the new pane's shell is up, so the
//! command after them in a script has one to type into.

use std::time::Duration;

use gpui::{App, FutureExt, Subscription};
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::ControlReply;
use multishell_daemon::{Client, WindowAsk};
use serde_json::Value;
use tokio::sync::oneshot;

use super::{json_reply, main_window};
use crate::hosts::Hosts;
use crate::terminal::TerminalPaneEvent;
use crate::workspace_state::saved_workspace;

/// A shell that is slower than this is answered for without it.
const SHELL_WAIT: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub(super) struct OpenedPane {
    pub(super) pane: SessionId,
    pub(super) printed: Value,
}

pub(super) fn answer_once_shell_is_up(
    opened: Result<OpenedPane, ControlReply>,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let opened = match opened {
        Ok(opened) => opened,
        Err(refused) => return client.answer_window_request(ask, refused),
    };
    cx.spawn(async move |cx| {
        if let Some((started, _watching)) = cx.update(|cx| shell_start(opened.pane, cx)) {
            let waited = started.with_timeout(SHELL_WAIT, cx.background_executor());
            waited.await.ok();
        }
        client.answer_window_request(ask, json_reply(&opened.printed));
    })
    .detach();
}

/// `None` where the shell is up already, or waits on a host that is away.
fn shell_start(id: SessionId, cx: &mut App) -> Option<(oneshot::Receiver<()>, Subscription)> {
    let workspace = saved_workspace(cx)?;
    let worktree = workspace.worktree(&workspace.session(id)?.worktree_id)?;
    let host = workspace.project(&worktree.project_id)?.host.as_deref();
    Hosts::client(host, cx)?;
    let window = main_window(cx)?.read(cx).ok()?;
    let pane = window.panes().read(cx).pane(id)?.clone();
    if pane.read(cx).has_shell() {
        return None;
    }
    let (ended, start) = oneshot::channel();
    let mut ended = Some(ended);
    let watching = cx.subscribe(&pane, move |_, event, _| {
        let has_ended = matches!(
            event,
            TerminalPaneEvent::Started | TerminalPaneEvent::CouldNotStart(_)
        );
        if has_ended && let Some(ended) = ended.take() {
            ended.send(()).ok();
        }
    });
    Some((start, watching))
}

#[cfg(test)]
mod tests {
    use multishell_daemon::control::{NewTabOrder, control_id};

    use super::*;
    use crate::scratch_project::scratch;
    use crate::window_requests::{MainWindow, new_tab};
    use crate::workspace::tests::show_window_in;

    #[test]
    fn a_tab_opened_where_no_one_is_looking_is_answered_for_once_its_shell_has_started() {
        let mut scratch = scratch();
        let window = show_window_in(&mut scratch.cx);
        let order = NewTabOrder {
            worktree_id: control_id::worktree(&scratch.repository.display().to_string()),
            agent_id: None,
            task: None,
            command: None,
        };

        let opened = scratch.cx.update(|cx| {
            cx.set_global(MainWindow(window));
            new_tab(&order, cx).unwrap()
        });
        scratch.cx.run_until_parked();
        let (mut started, _watching) = scratch
            .cx
            .update(|cx| shell_start(opened.pane, cx))
            .unwrap();
        assert!(started.try_recv().is_err());

        scratch.cx.executor().advance_clock(Duration::from_secs(1));
        scratch.until(|_| started.try_recv().is_ok());
    }

    #[test]
    fn a_tab_whose_machine_has_no_daemon_is_answered_for_at_once() {
        let (_folder, store) = crate::workspace::tests::store_with_a_project_on(Some("box"));
        let (cx, window) = crate::workspace::tests::window_over(store);
        let order = NewTabOrder {
            worktree_id: control_id::worktree("/repos/demo"),
            agent_id: None,
            task: None,
            command: None,
        };

        let opened = cx.update(|cx| {
            cx.set_global(MainWindow(window));
            new_tab(&order, cx).unwrap()
        });
        cx.run_until_parked();

        assert!(cx.update(|cx| shell_start(opened.pane, cx)).is_none());
    }
}
