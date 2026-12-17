//! Quit and the window's close button, which ask first while a shell the quit
//! would end is open. `multishell quit` refuses instead and never asks.

use gpui::{AnyWindowHandle, App};

use crate::platform;
use crate::questions::{Confirmation, confirm};
use crate::words::t;
use crate::workspace::workspace_window;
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
        return platform::quit(cx);
    };
    let window = cx
        .active_window()
        .or_else(|| workspace_window(cx).map(AnyWindowHandle::from));
    let asked = window.and_then(|window| {
        let asking = window.update(cx, |_, window, cx| {
            window.activate_window();
            confirm(
                Confirmation::Quit,
                &t!("quit-title"),
                &message,
                &t!("action-quit"),
                window,
                cx,
            )
        });
        asking.ok()
    });
    let Some(answer) = asked else {
        return platform::quit(cx);
    };
    cx.spawn(async move |cx| match answer.await {
        true => cx.update(platform::quit),
        false => platform::keep_running(),
    })
    .detach();
}

/// The live shells on this machine, and how many of them hold a working agent.
/// A host's shells outlive the app, so they are not counted.
fn terminals_ended_by_quitting(cx: &App) -> (usize, usize) {
    let panes = workspace_window(cx)
        .and_then(|window| window.read(cx).ok())
        .map(|workspace| workspace.panes().read(cx));
    let (Some(panes), Some(saved)) = (panes, saved_workspace(cx)) else {
        return (0, 0);
    };
    let ended = saved.sessions.iter().filter(|session| {
        panes.has_shell(session.id, cx)
            && saved
                .host_of(&session.worktree_id)
                .is_some_and(|host| host.is_none())
    });
    ended.fold((0, 0), |(terminals, working), session| {
        let is_working = panes.is_agent_working_in(&[session.id], cx);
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
