//! What the app keeps of agents beyond each summary: when it came, a finish's
//! runtime, a worktree's own state, and whether the board covers the panes.

use multishell_core::model::worktree::WorktreeId;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{App, Global};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{Client, SessionState, SessionSummary, StateNews, WorktreeStateEvent};

use super::elapsed::began;
use crate::detail_cover::{DetailCover, cover_detail, shown_cover, take_down};
use crate::notifications;

#[derive(Default)]
struct AgentActivity {
    /// A summary's ages are how long before it was sent; this is when it came.
    received: HashMap<PaneId, ContinuousInstant>,
    /// The duration a finish carried, kept while the pane stays in that state.
    runtimes: HashMap<PaneId, (SessionState, Duration)>,
    /// A report naming only a directory, which its row's dot shows.
    worktree_states: HashMap<WorktreeId, SessionState>,
}

impl Global for AgentActivity {}

pub(crate) fn is_board_shown(cx: &App) -> bool {
    shown_cover(cx) == Some(DetailCover::AgentsDashboard)
}

pub(crate) fn set_board_shown(is_shown: bool, cx: &mut App) {
    if is_shown {
        cover_detail(DetailCover::AgentsDashboard, cx);
    } else {
        take_down(DetailCover::AgentsDashboard, cx);
    }
}

/// The menu key, which goes back to the worktree the second time.
pub(crate) fn toggle_board(cx: &mut App) {
    set_board_shown(!is_board_shown(cx), cx);
}

pub(crate) fn hear_summary(pane: PaneId, summary: &SessionSummary, cx: &mut App) {
    let activity = cx.default_global::<AgentActivity>();
    activity.received.insert(pane, ContinuousInstant::now());
    if activity
        .runtimes
        .get(&pane)
        .is_some_and(|(state, _)| Some(*state) != summary.state)
    {
        activity.runtimes.remove(&pane);
    }
    notifications::pane_state_moved(pane, summary.state, cx);
}

pub(crate) fn hear_news(pane: PaneId, news: &StateNews, summary: &SessionSummary, cx: &mut App) {
    let runtimes = &mut cx.default_global::<AgentActivity>().runtimes;
    match news.duration {
        Some(duration) => runtimes.insert(pane, (news.state, duration)),
        None => runtimes.remove(&pane),
    };
    notifications::hear_pane_news(pane, news, summary, cx);
}

/// Reports naming only a worktree's directory, from the host's daemon. As the
/// connection ends its dots go: the next is told what stands, not what ended.
pub(crate) fn hear_worktree_states(client: &Client, cx: &mut App) {
    let mut events = client.worktree_state_events();
    cx.spawn(async move |cx| {
        let mut told_of = HashSet::new();
        while let Some(event) = events.recv().await {
            if let WorktreeStateEvent::Changed { worktree, .. } = &event {
                told_of.insert(WorktreeId::new(worktree));
            }
            cx.update(|cx| take_worktree_event(event, cx));
        }
        cx.update(|cx| {
            forget_worktrees_but(|worktree| !told_of.contains(worktree), cx);
            cx.refresh_windows();
        });
    })
    .detach();
}

fn take_worktree_event(event: WorktreeStateEvent, cx: &mut App) {
    match event {
        WorktreeStateEvent::Changed {
            worktree, state, ..
        } => {
            let worktree = WorktreeId::new(&worktree);
            let states = &mut cx.default_global::<AgentActivity>().worktree_states;
            match state {
                Some(state) => states.insert(worktree.clone(), state),
                None => states.remove(&worktree),
            };
            notifications::worktree_state_moved(&worktree, state, cx);
            cx.refresh_windows();
        }
        WorktreeStateEvent::News { worktree, news } => {
            notifications::hear_worktree_news(&WorktreeId::new(&worktree), &news, cx);
        }
    }
}

/// When a span the pane's summary reports as `age` began.
pub(crate) fn began_for(
    pane: PaneId,
    age: Option<Duration>,
    cx: &App,
) -> Option<ContinuousInstant> {
    began(age, received(pane, cx)?)
}

/// How long ago the pane's last summary came, which its ages are counted from.
pub(crate) fn since_summary(pane: PaneId, cx: &App) -> Option<Duration> {
    Some(received(pane, cx)?.elapsed())
}

fn received(pane: PaneId, cx: &App) -> Option<ContinuousInstant> {
    cx.try_global::<AgentActivity>()?
        .received
        .get(&pane)
        .copied()
}

/// How long the command whose finish put the pane in `state` ran.
pub(crate) fn runtime(pane: PaneId, state: Option<SessionState>, cx: &App) -> Option<Duration> {
    let (finished, runtime) = cx.try_global::<AgentActivity>()?.runtimes.get(&pane)?;
    (Some(*finished) == state).then_some(*runtime)
}

pub(crate) fn worktree_state(worktree: &WorktreeId, cx: &App) -> Option<SessionState> {
    cx.try_global::<AgentActivity>()?
        .worktree_states
        .get(worktree)
        .copied()
}

/// Drops what is kept of panes whose sessions have gone.
pub(crate) fn forget_panes_but(kept: impl Fn(PaneId) -> bool, cx: &mut App) {
    if !cx.has_global::<AgentActivity>() {
        return;
    }
    let activity = cx.global_mut::<AgentActivity>();
    activity.received.retain(|pane, _| kept(*pane));
    activity.runtimes.retain(|pane, _| kept(*pane));
}

/// Drops the states of worktrees no project lists any more, so one created
/// again at the same path starts clear.
pub(crate) fn forget_worktrees_but(kept: impl Fn(&WorktreeId) -> bool, cx: &mut App) {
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

#[cfg(test)]
mod tests {
    use multishell_daemon::control::{ReportedState, SessionStateReport};
    use multishell_daemon::{
        DaemonSetup, GitWatchOrder, WatchedProject, WatchedWorktree, connect_in_process,
    };

    use super::*;
    use crate::hosts::Hosts;
    use crate::scratch_project::scratch;

    #[test]
    fn a_worktrees_dot_goes_with_the_connection_that_told_of_it() {
        let mut scratch = scratch();
        let folder = WorktreeId::new(&scratch.repository);
        let runtime = scratch.cx.update(|cx| Hosts::runtime(cx)).unwrap();
        let connecting = connect_in_process(DaemonSetup::default());
        let client = runtime.block_on(connecting).unwrap();
        scratch.cx.update(|cx| hear_worktree_states(&client, cx));
        client.watch_git(GitWatchOrder {
            projects: vec![WatchedProject {
                folder: folder.to_path_buf(),
                worktrees: vec![WatchedWorktree {
                    folder: folder.to_path_buf(),
                    ..WatchedWorktree::default()
                }],
                ..WatchedProject::default()
            }],
            ..GitWatchOrder::default()
        });
        drop(client.report(SessionStateReport {
            working_directory: Some(folder.display().to_string()),
            ..SessionStateReport::new(ReportedState::Attention)
        }));
        let state = |cx: &mut gpui::TestAppContext| cx.update(|cx| worktree_state(&folder, cx));
        scratch.until(|cx| state(cx) == Some(SessionState::Waiting));

        drop(client);

        scratch.until(|cx| state(cx).is_none());
    }
}
