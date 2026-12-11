//! What the app keeps of agents beyond each summary: when it came, a finish's
//! runtime, a worktree's own state, and whether the board covers the panes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, Global};
use multishell_core::shared::id::SessionId;
use multishell_daemon::{Client, SessionState, SessionSummary, StateNews, WorktreeStateEvent};

use super::elapsed::began;
use crate::notifications;

#[derive(Default)]
struct AgentActivity {
    /// A summary's ages are how long before it was sent; this is when it came.
    received: HashMap<SessionId, Instant>,
    /// The duration a finish carried, kept while the pane stays in that state.
    runtimes: HashMap<SessionId, (SessionState, f64)>,
    /// A report naming only a directory, which its row's dot shows.
    worktree_states: HashMap<PathBuf, SessionState>,
}

impl Global for AgentActivity {}

/// Apart from the rest, so the window can observe it without waking on every summary.
#[derive(Default)]
pub(crate) struct BoardCover {
    pub(crate) is_shown: bool,
}

impl Global for BoardCover {}

pub(crate) fn is_board_shown(cx: &App) -> bool {
    cx.try_global::<BoardCover>()
        .is_some_and(|cover| cover.is_shown)
}

pub(crate) fn set_board_shown(is_shown: bool, cx: &mut App) {
    if is_board_shown(cx) != is_shown {
        cx.set_global(BoardCover { is_shown });
    }
}

/// The menu key, which goes back to the worktree the second time.
pub(crate) fn toggle_board(cx: &mut App) {
    set_board_shown(!is_board_shown(cx), cx);
}

pub(crate) fn hear_summary(pane: SessionId, summary: &SessionSummary, cx: &mut App) {
    let activity = cx.default_global::<AgentActivity>();
    activity.received.insert(pane, Instant::now());
    if activity
        .runtimes
        .get(&pane)
        .is_some_and(|(state, _)| Some(*state) != summary.state)
    {
        activity.runtimes.remove(&pane);
    }
    notifications::pane_state_moved(pane, summary.state, cx);
}

pub(crate) fn hear_news(pane: SessionId, news: &StateNews, summary: &SessionSummary, cx: &mut App) {
    let runtimes = &mut cx.default_global::<AgentActivity>().runtimes;
    match news.duration {
        Some(duration) => runtimes.insert(pane, (news.state, duration)),
        None => runtimes.remove(&pane),
    };
    notifications::hear_pane_news(pane, news, summary, cx);
}

/// Reports naming only a worktree's directory, from the host's daemon.
pub(crate) fn hear_worktree_states(client: &Client, cx: &mut App) {
    let mut events = client.worktree_state_events();
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            cx.update(|cx| take_worktree_event(event, cx));
        }
    })
    .detach();
}

fn take_worktree_event(event: WorktreeStateEvent, cx: &mut App) {
    match event {
        WorktreeStateEvent::Changed {
            worktree, state, ..
        } => {
            let states = &mut cx.default_global::<AgentActivity>().worktree_states;
            match state {
                Some(state) => states.insert(worktree.clone(), state),
                None => states.remove(&worktree),
            };
            notifications::worktree_state_moved(&worktree, state, cx);
            cx.refresh_windows();
        }
        WorktreeStateEvent::News { worktree, news } => {
            notifications::hear_worktree_news(&worktree, &news, cx);
        }
    }
}

/// When a span the pane's summary reports as `age` began.
pub(crate) fn began_for(pane: SessionId, age: Option<Duration>, cx: &App) -> Option<Instant> {
    began(age, received(pane, cx)?)
}

/// How long ago the pane's last summary came, which its ages are counted from.
pub(crate) fn since_summary(pane: SessionId, cx: &App) -> Option<Duration> {
    Some(received(pane, cx)?.elapsed())
}

fn received(pane: SessionId, cx: &App) -> Option<Instant> {
    cx.try_global::<AgentActivity>()?
        .received
        .get(&pane)
        .copied()
}

/// How long the command whose finish put the pane in `state` ran.
pub(crate) fn runtime(pane: SessionId, state: Option<SessionState>, cx: &App) -> Option<f64> {
    let (finished, runtime) = cx.try_global::<AgentActivity>()?.runtimes.get(&pane)?;
    (Some(*finished) == state).then_some(*runtime)
}

pub(crate) fn worktree_state(worktree: &Path, cx: &App) -> Option<SessionState> {
    cx.try_global::<AgentActivity>()?
        .worktree_states
        .get(worktree)
        .copied()
}

/// Drops what is kept of panes whose sessions have gone.
pub(crate) fn forget_panes_but(kept: impl Fn(SessionId) -> bool, cx: &mut App) {
    if !cx.has_global::<AgentActivity>() {
        return;
    }
    let activity = cx.global_mut::<AgentActivity>();
    activity.received.retain(|pane, _| kept(*pane));
    activity.runtimes.retain(|pane, _| kept(*pane));
}

/// Drops the states of worktrees no project lists any more, so one created
/// again at the same path starts clear.
pub(crate) fn forget_worktrees_but(kept: impl Fn(&Path) -> bool, cx: &mut App) {
    if !cx.has_global::<AgentActivity>() {
        return;
    }
    let activity = cx.global_mut::<AgentActivity>();
    activity
        .worktree_states
        .retain(|worktree, _| kept(worktree));
}

#[cfg(test)]
pub(crate) fn take_worktree_event_for_test(event: WorktreeStateEvent, cx: &mut App) {
    take_worktree_event(event, cx);
}
