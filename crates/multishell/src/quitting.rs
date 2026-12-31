//! Quit and the window's close button, which ask first while a shell the quit
//! would end is open. `multishell quit` refuses instead and never asks.

use gpui::{AnyWindowHandle, App};
use multishell_core::model::project::Host;
use multishell_core::model::session::TerminalSession;
use multishell_core::model::workspace::SavedWorkspace;

use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::questions::{Confirmation, confirm};
use crate::words::t;
use crate::workspace::{open_workspace, workspace_window};
use crate::workspace_state::saved_workspace;

/// The Dock's Quit and a log out ask as the menu's Quit does.
#[cfg(target_os = "macos")]
pub(crate) fn answer_system_quits(
    mut quits: tokio::sync::mpsc::UnboundedReceiver<()>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        while quits.recv().await.is_some() {
            cx.update(ask_or_quit);
        }
    })
    .detach();
}

/// Deferred, as the key or click that asks holds the window the question
/// goes up in.
pub(crate) fn request_quit(cx: &mut App) {
    cx.defer(ask_or_quit);
}

fn ask_or_quit(cx: &mut App) {
    let (terminals, working) = terminals_ended_by_quitting(cx);
    let Some(message) = quit_message(terminals, working) else {
        return multishell_platform::quit(cx);
    };
    let window = cx
        .active_window()
        .or_else(|| workspace_window(cx).map(AnyWindowHandle::from));
    let asked = window.and_then(|window| {
        let asking = window.update(cx, |_, window, cx| {
            window.activate_window();
            confirm(
                Confirmation::Quit,
                AlertWords::new(t!("quit-title"), message),
                &t!("action-quit"),
                window,
                cx,
            )
        });
        asking.ok()
    });
    let Some(answer) = asked else {
        return multishell_platform::quit(cx);
    };
    cx.spawn(async move |cx| match answer.await {
        true => cx.update(multishell_platform::quit),
        false => multishell_platform::keep_running(),
    })
    .detach();
}

/// A host's shells outlive the app, whose daemon alone goes with it.
pub(crate) fn is_ended_by_quitting(session: &TerminalSession, saved: &SavedWorkspace) -> bool {
    saved.host_of(&session.worktree_id) == Some(Host::ThisMachine)
}

/// The live shells a quit ends, and how many of them hold a working agent.
fn terminals_ended_by_quitting(cx: &App) -> (usize, usize) {
    let panes = open_workspace(cx).map(|workspace| workspace.panes().read(cx));
    let (Some(panes), Some(saved)) = (panes, saved_workspace(cx)) else {
        return (0, 0);
    };
    let ended = saved
        .sessions
        .iter()
        .filter(|session| panes.has_shell(session.id) && is_ended_by_quitting(session, saved));
    ended.fold((0, 0), |(terminals, working), session| {
        let is_working = panes.is_agent_working_in(&[session.id]);
        (terminals + 1, working + usize::from(is_working))
    })
}

/// `None` where a quit ends nothing, so nothing is asked. A shell at its prompt loses nothing and
/// an agent mid-task loses the task, so they are counted apart.
fn quit_message(terminals: usize, working: usize) -> Option<String> {
    if terminals == 0 {
        return None;
    }
    let open = t!("quit-terminals-open", count = terminals);
    if working == 0 {
        return Some(open);
    }
    Some(format!(
        "{open} {}",
        t!("quit-agents-working", count = working)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quit_question_counts_shells_and_working_agents_apart_and_asks_nothing_with_neither() {
        assert_eq!(quit_message(0, 0), None);
        assert_eq!(
            quit_message(1, 0).unwrap(),
            "One terminal is still open and will be closed."
        );
        assert_eq!(
            quit_message(3, 1).unwrap(),
            "3 terminals are still open and will be closed. \
             One of them has an agent that is still working."
        );
        assert_eq!(
            quit_message(3, 2).unwrap(),
            "3 terminals are still open and will be closed. \
             2 of them have agents that are still working."
        );
    }
}
