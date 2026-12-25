//! `tabs open` and `panes split` answer once the new pane's shell is up, so the
//! command after them in a script has one to type into.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, FutureExt, Subscription};
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::ControlRefusal;
use serde_json::Value;
use tokio::sync::oneshot;

use super::pending_answer::PendingAnswer;
use super::{json_reply, open_pane};
use crate::hosts::Hosts;
use crate::terminal::TerminalPaneEvent;
use crate::workspace_state::saved_workspace;

/// A shell that is slower than this is answered for without it. The first one waits
/// for the login shell's environment, 8 s at most, and the helper gives up at 30.
const SHELL_WAIT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub(super) struct OpenedPane {
    pub(super) pane: PaneId,
    pub(super) printed: Value,
}

pub(super) fn answer_once_shell_is_up(
    opened: Result<OpenedPane, ControlRefusal>,
    pending: PendingAnswer,
    cx: &mut App,
) {
    let opened = match opened {
        Ok(opened) => opened,
        Err(refusal) => return pending.refuse(refusal),
    };
    cx.spawn(async move |cx| {
        if let Some((started, _watching)) = cx.update(|cx| shell_start(opened.pane, cx)) {
            let waited = started.with_timeout(SHELL_WAIT, cx.background_executor());
            waited.await.ok();
        }
        pending.answer(json_reply(&opened.printed));
    })
    .detach();
}

/// `None` where the pane can be typed into already, or waits on a host that is away.
fn shell_start(id: PaneId, cx: &mut App) -> Option<(oneshot::Receiver<()>, [Subscription; 2])> {
    let workspace = saved_workspace(cx)?;
    let host = workspace.host_of(&workspace.session(id)?.worktree_id)?;
    Hosts::client(host.remote_name(), cx)?;
    let pane = open_pane(id, cx)?;
    if pane.read(cx).has_shell_with_screen() {
        return None;
    }
    let (ended, start) = oneshot::channel();
    let ended = Rc::new(Cell::new(Some(ended)));
    let end = move || {
        if let Some(ended) = ended.take() {
            ended.send(()).ok();
        }
    };
    let end_on_failure = end.clone();
    let watching = [
        cx.observe(&pane, move |pane, cx| {
            if pane.read(cx).has_shell_with_screen() {
                end();
            }
        }),
        cx.subscribe(&pane, move |_, event, _| {
            if matches!(event, TerminalPaneEvent::CouldNotStart(_)) {
                end_on_failure();
            }
        }),
    ];
    Some((start, watching))
}

#[cfg(test)]
mod tests {
    use multishell_daemon::control::{NewTabOrder, control_id};

    use super::*;
    use crate::scratch_project::scratch;
    use crate::window_requests::pane_requests::new_tab;
    use crate::workspace::tests::show_window_in;

    #[test]
    fn a_tab_opened_where_no_one_is_looking_is_answered_for_once_its_shell_has_started() {
        let mut scratch = scratch();
        show_window_in(&mut scratch.cx);
        let order = NewTabOrder {
            worktree: control_id::worktree(&scratch.repository),
            agent_id: None,
            task: None,
            command: None,
        };

        let opened = scratch.cx.update(|cx| new_tab(&order, cx).unwrap());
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
    fn a_shell_with_no_screen_yet_is_waited_for_until_it_can_be_read() {
        let mut scratch = scratch();
        show_window_in(&mut scratch.cx);
        let order = NewTabOrder {
            worktree: control_id::worktree(&scratch.repository),
            agent_id: None,
            task: None,
            command: None,
        };
        let opened = scratch.cx.update(|cx| new_tab(&order, cx).unwrap());
        scratch.cx.run_until_parked();
        let pane = scratch.cx.update(|cx| open_pane(opened.pane, cx).unwrap());
        pane.update(&mut scratch.cx, |pane, cx| pane.hold_shell_for_test(cx));

        let (mut started, _watching) = scratch
            .cx
            .update(|cx| shell_start(opened.pane, cx))
            .expect("nothing typed would reach it yet");
        assert!(started.try_recv().is_err());

        pane.update(&mut scratch.cx, |pane, cx| pane.print_for_test("$ ", cx));
        scratch.cx.run_until_parked();
        assert!(started.try_recv().is_ok());
    }

    #[test]
    fn a_tab_whose_machine_has_no_daemon_is_answered_for_at_once() {
        let (_folder, store) = crate::workspace::tests::store_with_a_project_on(Some("box"));
        let (cx, _window) = crate::workspace::tests::window_over(store);
        let order = NewTabOrder {
            worktree: control_id::worktree("/repos/demo"),
            agent_id: None,
            task: None,
            command: None,
        };

        let opened = cx.update(|cx| new_tab(&order, cx).unwrap());
        cx.run_until_parked();

        assert!(cx.update(|cx| shell_start(opened.pane, cx)).is_none());
    }
}
