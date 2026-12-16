//! `panes type`, `paste`, `key` and `read`: what the helper puts in a pane's
//! terminal and reads from it, the keyboard staying where it was.

use gpui::{App, Context, Window};
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::{ControlKey, ControlRefusal, ControlReply};
use uuid::Uuid;

use super::main_window;
use crate::terminal::TerminalPane;
use crate::workspace_state::saved_workspace;

pub(super) fn type_into_pane(
    id: Uuid,
    text: &str,
    pressing_return: bool,
    cx: &mut App,
) -> ControlReply {
    reached(id, cx, |pane, window, cx| {
        pane.type_from_helper(text, pressing_return, window, cx)
    })
}

pub(super) fn paste_into_pane(id: Uuid, text: &str, cx: &mut App) -> ControlReply {
    reached(id, cx, |pane, _, cx| pane.paste_from_helper(text, cx))
}

pub(super) fn press_keys(id: Uuid, keys: &[ControlKey], cx: &mut App) -> ControlReply {
    let pressed = in_live_pane(id, cx, |pane, window, cx| {
        if let Some(unknown) = keys.iter().find(|key| !key.is_known()) {
            return Err(ControlRefusal::NoKey {
                name: unknown.key.clone(),
            });
        }
        Ok(pane.press_from_helper(keys, window, cx))
    });
    done_if_reached(id, pressed.flatten())
}

pub(super) fn read_pane(id: Uuid, including_scrollback: bool, cx: &mut App) -> ControlReply {
    match in_live_pane(id, cx, |pane, _, _| pane.text(including_scrollback)) {
        Ok(Some(text)) => ControlReply::output(text),
        Ok(None) => ControlReply::refused(ControlRefusal::PaneNotLive { id }),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

fn reached(
    id: Uuid,
    cx: &mut App,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> bool,
) -> ControlReply {
    let has_reached = in_live_pane(id, cx, act);
    done_if_reached(id, has_reached)
}

/// A shell whose screen has yet to come takes nothing typed.
fn done_if_reached(id: Uuid, has_reached: Result<bool, ControlRefusal>) -> ControlReply {
    match has_reached {
        Ok(true) => ControlReply::done(),
        Ok(false) => ControlReply::refused(ControlRefusal::PaneNotLive { id }),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

/// `act` on the pane where its shell has started, on screen or not.
pub(super) fn in_live_pane<R>(
    id: Uuid,
    cx: &mut App,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> R,
) -> Result<R, ControlRefusal> {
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
            Ok(pane.update(cx, |pane, cx| act(pane, window, cx)))
        })
        .map_err(|_| ControlRefusal::NoWindow {})?
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::window_requests::MainWindow;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn each_request_on_a_terminal_needs_a_pane_whose_shell_has_started() {
        let (_folder, mut store) = store_with_one_project();
        let repository = Path::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        cx.run_until_parked();
        let pane = tab.focused_session_id.uuid();
        let missing = Uuid::from_u128(9);

        for (id, refusal) in [
            (missing, ControlRefusal::NoPane { id: missing }),
            (pane, ControlRefusal::PaneNotLive { id: pane }),
        ] {
            let replies = cx.update(|cx| {
                [
                    type_into_pane(id, "ls", true, cx),
                    paste_into_pane(id, "ls", cx),
                    press_keys(id, &[ControlKey::parse("ctrl-c").unwrap()], cx),
                    read_pane(id, true, cx),
                ]
            });
            for reply in replies {
                assert_eq!(reply, ControlReply::refused(refusal.clone()));
            }
        }
    }
}
