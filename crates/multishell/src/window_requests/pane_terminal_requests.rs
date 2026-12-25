//! `panes type`, `paste`, `key` and `read`: what the helper puts in a pane's
//! terminal and reads from it, the keyboard staying where it was.

use gpui::{App, Context, Window};
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlKey, ControlRefusal, ControlReply};
use uuid::Uuid;

use crate::terminal::TerminalPane;
use crate::workspace::workspace_window;
use crate::workspace_state::saved_workspace;

pub(super) fn type_into_pane(
    id: Uuid,
    text: &str,
    pressing_return: bool,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    reached(id, cx, |pane, window, cx| {
        pane.type_from_helper(text, pressing_return, window, cx)
    })
}

pub(super) fn paste_into_pane(id: Uuid, text: &str, cx: &mut App) -> Result<(), ControlRefusal> {
    reached(id, cx, |pane, _, cx| pane.paste_from_helper(text, cx))
}

pub(super) fn press_keys(
    id: Uuid,
    keys: &[ControlKey],
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let has_reached = in_live_pane(id, cx, |pane, window, cx| {
        if let Some(unknown) = keys.iter().find(|key| !key.is_known()) {
            return Err(ControlRefusal::NoKey {
                name: unknown.key.clone(),
            });
        }
        Ok(pane.press_from_helper(keys, window, cx))
    })??;
    refused_unless_reached(id, has_reached)
}

pub(super) fn read_pane(
    id: Uuid,
    including_scrollback: bool,
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    in_live_pane(id, cx, |pane, _, _| pane.text(including_scrollback))?
        .map(ControlReply::output)
        .ok_or(ControlRefusal::PaneNotLive { id })
}

fn reached(
    id: Uuid,
    cx: &mut App,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> bool,
) -> Result<(), ControlRefusal> {
    refused_unless_reached(id, in_live_pane(id, cx, act)?)
}

/// A shell whose screen has yet to come takes nothing typed.
fn refused_unless_reached(id: Uuid, has_reached: bool) -> Result<(), ControlRefusal> {
    match has_reached {
        true => Ok(()),
        false => Err(ControlRefusal::PaneNotLive { id }),
    }
}

/// `act` on the pane where its shell has started, on screen or not.
pub(super) fn in_live_pane<R>(
    id: Uuid,
    cx: &mut App,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> R,
) -> Result<R, ControlRefusal> {
    let session = PaneId::from_uuid(id);
    saved_workspace(cx)
        .and_then(|workspace| workspace.tab_owning(session))
        .ok_or(ControlRefusal::NoPane { id })?;
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    handle
        .update(cx, |workspace, window, cx| {
            let panes = workspace.panes().read(cx);
            let pane = panes
                .pane(session)
                .filter(|_| panes.has_shell(session))
                .cloned()
                .ok_or(ControlRefusal::PaneNotLive { id })?;
            Ok(pane.update(cx, |pane, cx| act(pane, window, cx)))
        })
        .map_err(|_| ControlRefusal::NoWindow {})?
}

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;
    use std::path::Path;

    use gpui::VisualTestContext;

    use super::*;
    use crate::terminal::change_settings_for_test;
    use crate::terminal::daemon_session_for_test::DaemonSession;
    use crate::window_requests::tests::{REPOSITORY, a_pane_in_each_worktree};
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn each_request_on_a_terminal_needs_a_pane_whose_shell_has_started() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new("/repos/demo");
        let tab = store.open_tab(repository, None, None).unwrap();
        store.select_worktree(Some(repository));
        let (cx, _window) = window_over(store);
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
                    read_pane(id, true, cx).map(|_| ()),
                ]
            });
            for reply in replies {
                assert_eq!(reply, Err(refusal.clone()));
            }
        }
    }

    #[test]
    fn what_the_helper_types_presses_and_pastes_reaches_a_pane_out_of_view_and_leaves_the_view() {
        let mut opened = a_pane_in_each_worktree();
        opened.cx.executor().allow_parking();
        let session = DaemonSession::open();
        let (window, pane) = (opened.window, opened.out_of_view);
        window
            .update(&mut opened.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| session.show_in(pane, cx));
            })
            .unwrap();
        let key = |name: &str| ControlKey {
            key: name.to_owned(),
            modifiers: Vec::new(),
        };
        let id = pane.uuid();

        let typed = opened.cx.update(|cx| type_into_pane(id, "one", true, cx));
        session.echoed_times(2, "one");
        let replies = opened.cx.update(|cx| {
            [
                press_keys(id, &[key("q"), key("nosuch")], cx),
                press_keys(id, &[key("t")], cx),
                paste_into_pane(id, "end", cx),
            ]
        });

        let no_key = ControlRefusal::NoKey {
            name: "nosuch".to_owned(),
        };
        assert_eq!(typed, Ok(()));
        assert_eq!(replies, [Err(no_key), Ok(()), Ok(())]);
        let echoed = session.echoed_through("end");
        assert!(!echoed.contains('q'), "{echoed:?}");
        assert!(echoed.contains('t'), "{echoed:?}");
        opened.cx.update(|cx| {
            let selected = saved_workspace(cx).unwrap().selected_worktree_id.clone();
            assert_eq!(selected.as_deref(), Some(Path::new(REPOSITORY)));
        });
    }

    #[test]
    fn an_image_is_saved_for_an_all_panes_paste_key_the_user_presses_and_not_the_helper() {
        let mut opened = a_pane_in_each_worktree();
        for pane in [opened.in_view, opened.out_of_view] {
            opened.start_a_shell_in(pane, &multishell_daemon::SessionSummary::default());
        }
        opened
            .window
            .update(&mut opened.cx, |_, window, _| window.activate_window())
            .unwrap();
        opened.cx.run_until_parked();
        let (_scratch, drops) = opened.copy_an_image();
        opened.cx.update(|cx| {
            change_settings_for_test(
                |settings| {
                    let keybind = "all:ctrl+b=paste_from_clipboard";
                    settings.keybinds.apply(keybind).unwrap();
                },
                cx,
            );
        });
        opened
            .window
            .update(&mut opened.cx, |workspace, window, cx| {
                for id in [opened.in_view, opened.out_of_view] {
                    let pane = workspace.panes().read(cx).pane(id).unwrap().clone();
                    pane.update(cx, |pane, cx| pane.print_for_test("$ ", cx));
                }
                window.refresh();
            })
            .unwrap();
        opened.cx.run_until_parked();

        let key = ControlKey::parse("ctrl-b").unwrap();
        let id = opened.in_view.uuid();
        let pressed = opened.cx.update(|cx| press_keys(id, &[key], cx));
        opened.cx.run_until_parked();
        assert_eq!(pressed, Ok(()));
        assert!(!drops.exists());

        let mut visual = VisualTestContext::from_window(opened.window.into(), &opened.cx);
        visual.simulate_keystrokes("ctrl-b");
        assert!(drops.exists());
    }

    #[test]
    fn a_read_gives_the_screen_and_only_when_asked_what_has_scrolled_off_it() {
        let mut opened = a_pane_in_each_worktree();
        let (window, pane) = (opened.window, opened.out_of_view);
        opened.start_a_shell_in(pane, &multishell_daemon::SessionSummary::default());
        let lines: Vec<String> = (1..=30).map(|line| format!("line {line:02}")).collect();
        window
            .update(&mut opened.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| pane.print_for_test(&lines.join("\r\n"), cx));
            })
            .unwrap();

        let [screen, whole] = [false, true].map(|including_scrollback| {
            let read = |cx: &mut App| read_pane(pane.uuid(), including_scrollback, cx);
            opened.cx.update(read).unwrap().output.unwrap()
        });

        assert!(screen.contains("line 30"), "{screen}");
        assert!(!screen.contains("line 01"), "{screen}");
        assert!(
            whole.contains("line 01") && whole.contains("line 30"),
            "{whole}"
        );
    }
}
