//! What runs in an action's tab, and since when. See docs/design/actions.md.

use std::collections::{HashMap, HashSet};

use gpui::{App, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{ActionRun, SessionState};

use super::{ActionStart, actions_of, last_session};
use crate::tabs::OpenPanes;

#[derive(Default)]
struct ActionRuns {
    /// Until each session's pane opens, so a relaunch runs none again.
    pending_starts: HashMap<PaneId, ActionStart>,
    running_since: HashMap<PaneId, ContinuousInstant>,
}

impl Global for ActionRuns {}

/// What an action's tab says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionRunState {
    Idle,
    Running { since: ContinuousInstant },
    Done,
    Failed,
}

/// The run counts from here, though it begins as the session's pane opens.
pub(super) fn begin_run(session: PaneId, start: ActionStart, cx: &mut App) {
    let runs = cx.default_global::<ActionRuns>();
    runs.pending_starts.insert(session, start);
    runs.running_since.insert(session, ContinuousInstant::now());
}

pub(super) fn running_since(session: PaneId, cx: &App) -> Option<ContinuousInstant> {
    let runs = cx.try_global::<ActionRuns>()?;
    runs.running_since.get(&session).copied()
}

pub(crate) fn run_state(
    name: &str,
    worktree: &WorktreeId,
    panes: &OpenPanes,
    cx: &App,
) -> ActionRunState {
    let Some(session) = last_session(name, worktree, cx) else {
        return ActionRunState::Idle;
    };
    let state = panes.summary(session).and_then(|it| it.state);
    state_of_run(running_since(session, cx), state)
}

pub(crate) fn is_any_action_running(worktree: &WorktreeId, panes: &OpenPanes, cx: &App) -> bool {
    actions_of(worktree, cx)
        .in_force
        .iter()
        .flatten()
        .any(|it| {
            let state = run_state(&it.name, worktree, panes, cx);
            matches!(state, ActionRunState::Running { .. })
        })
}

fn state_of_run(
    running_since: Option<ContinuousInstant>,
    state: Option<SessionState>,
) -> ActionRunState {
    match (running_since, state) {
        (Some(since), _) => ActionRunState::Running { since },
        (None, Some(SessionState::Done)) => ActionRunState::Done,
        (None, Some(SessionState::Failed)) => ActionRunState::Failed,
        (None, Some(SessionState::Running | SessionState::Waiting) | None) => ActionRunState::Idle,
    }
}

/// What the pane opening for `session` is to run, given once.
pub(crate) fn take_pending_start(session: PaneId, cx: &mut App) -> Option<ActionStart> {
    cx.default_global::<ActionRuns>()
        .pending_starts
        .remove(&session)
}

/// What the session's daemon says of its run, which a host's keeps while the
/// app is gone.
pub(crate) fn hear_run(session: PaneId, run: Option<ActionRun>, cx: &mut App) {
    let Some(run) = run else {
        return;
    };
    let running_since = &mut cx.default_global::<ActionRuns>().running_since;
    match run {
        ActionRun::Running { age } => {
            let now = ContinuousInstant::now();
            running_since
                .entry(session)
                .or_insert_with(|| now.checked_sub(age).unwrap_or(now));
        }
        ActionRun::Ended => {
            running_since.remove(&session);
        }
    }
}

pub(crate) fn forget_run(session: PaneId, cx: &mut App) {
    cx.default_global::<ActionRuns>()
        .running_since
        .remove(&session);
}

pub(crate) fn forget_sessions_but(saved: &HashSet<PaneId>, cx: &mut App) {
    let runs = cx.default_global::<ActionRuns>();
    runs.pending_starts.retain(|id, _| saved.contains(id));
    runs.running_since.retain(|id, _| saved.contains(id));
}
