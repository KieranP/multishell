//! A project's actions as the app runs them: what a worktree offers, the one
//! way any of them starts, and what runs in its tab. See Docs/design/actions.md.

mod editing;
mod offered;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use gpui::{App, Global};
use multishell_core::model::session::TerminalSession;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use multishell_core::shared::worktree_placeholder::PlaceholderValues;
use multishell_daemon::{ActionRun, SessionState, SessionSummary};

use crate::agents::agent_at_prompt;
use crate::questions::{Confirmation, confirm};
use crate::shared_settings::settings_in_file;
use crate::sidebar::show_worktree;
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace::workspace_window;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{display_name, is_being_written, require_folder, stage_of};
pub(crate) use editing::{remove_action, rename_action};
use offered::actions_in_force;
pub(crate) use offered::{OfferedAction, OfferedActions};

/// The script an action's tab starts with, and what it reads.
pub(crate) struct ActionStart {
    pub(crate) script: String,
    pub(crate) environment: Vec<(String, String)>,
}

#[derive(Default)]
struct ActionRuns {
    /// Until each session's pane opens, so a relaunch runs none again.
    pending_starts: HashMap<SessionId, ActionStart>,
    running_since: HashMap<SessionId, Instant>,
}

impl Global for ActionRuns {}

/// What an action's tab says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionRunState {
    Idle,
    Running { since: Instant },
    Done,
    Failed,
}

/// The actions `worktree` offers; none while a create or a removal has it.
pub(crate) fn actions_offered_in(worktree: &WorktreeId, cx: &App) -> OfferedActions {
    if is_busy(worktree, cx) {
        return OfferedActions::default();
    }
    saved_workspace(cx)
        .and_then(|workspace| workspace.project(&workspace.worktree(worktree)?.project_id))
        .map(|project| OfferedActions::of(project, settings_in_file(project.id(), cx)))
        .unwrap_or_default()
}

fn is_busy(worktree: &WorktreeId, cx: &App) -> bool {
    stage_of(worktree, cx).is_some() || is_being_written(worktree, cx)
}

/// Every way to start an action comes here, so one not in force, such as an
/// untrusted file's, never runs. Not from inside an update of the main window.
pub(crate) fn run_action(name: &str, worktree: &WorktreeId, cx: &mut App) {
    let Some(start) = start_ready(name, worktree, cx) else {
        return;
    };
    let last_ran_in = saved_workspace(cx).and_then(|it| action_session(it, worktree, name));
    let session = match last_ran_in {
        Some(session) if is_occupied(session, cx) => {
            return ask_to_restart(session, name.to_owned(), cx);
        }
        Some(session) => change(cx, |store| store.replace_action_session(session)),
        None => change(cx, |store| {
            let tab = store.open_action_tab(worktree, name)?;
            Some(tab.focused_session_id)
        }),
    };
    if let Some(session) = session.flatten() {
        begin(start, session, worktree, cx);
    }
}

/// `None` too where the worktree's folder is gone, which the user is told.
fn start_ready(name: &str, worktree: &WorktreeId, cx: &mut App) -> Option<ActionStart> {
    if is_busy(worktree, cx) {
        return None;
    }
    let start = start_in_force(name, worktree, cx)?;
    require_folder(worktree, cx).then_some(start)
}

/// The run starts as `session`'s pane opens, in view.
fn begin(start: ActionStart, session: SessionId, worktree: &WorktreeId, cx: &mut App) {
    let runs = cx.default_global::<ActionRuns>();
    runs.pending_starts.insert(session, start);
    runs.running_since.insert(session, Instant::now());
    show_worktree(worktree, cx);
}

/// Asks over what still runs in the action's tab. A rename takes the question
/// down, so it is asked again under the new name.
fn ask_to_restart(session: SessionId, name: String, cx: &mut App) {
    let Some(window) = workspace_window(cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        let mut asked = name;
        loop {
            let answer = window.update(cx, |_, window, cx| {
                confirm(
                    Confirmation::RestartAction(session, asked.clone()),
                    &t!("project-action-restart-title", name = asked.as_str()),
                    &t!("project-action-restart-message"),
                    &t!("project-action-restart-button"),
                    window,
                    cx,
                )
            });
            let Ok(answer) = answer else {
                return;
            };
            if answer.await {
                return cx.update(|cx| restart(session, cx));
            }
            let name_now = cx.update(|cx| action_in_force_in(session, cx).cloned());
            match name_now {
                Some(name) if name != asked => asked = name,
                Some(_) | None => return,
            }
        }
    })
    .detach();
}

fn restart(session: SessionId, cx: &mut App) {
    let Some(name) = action_in_force_in(session, cx).cloned() else {
        return;
    };
    let Some(worktree) = saved_workspace(cx)
        .and_then(|it| it.session(session))
        .map(|it| it.worktree_id.clone())
    else {
        return;
    };
    let Some(start) = start_ready(&name, &worktree, cx) else {
        return;
    };
    let replaced = change(cx, |store| store.replace_action_session(session));
    if let Some(session) = replaced.flatten() {
        begin(start, session, &worktree, cx);
    }
}

/// The action whose tab `session` is in, while it is in force.
pub(crate) fn action_in_force_in(session: SessionId, cx: &App) -> Option<&String> {
    let workspace = saved_workspace(cx)?;
    let session = workspace.session(session)?;
    let name = session.action_name.as_ref()?;
    let worktree = workspace.worktree(&session.worktree_id)?;
    let project = workspace.project(&worktree.project_id)?;
    let file = settings_in_file(project.id(), cx);
    actions_in_force(&project.settings, file)
        .any(|it| it.name == *name)
        .then_some(name)
}

fn start_in_force(name: &str, worktree: &WorktreeId, cx: &App) -> Option<ActionStart> {
    let workspace = saved_workspace(cx)?;
    let worktree = workspace.worktree(worktree)?;
    let project = workspace.project(&worktree.project_id)?;
    let file = settings_in_file(project.id(), cx);
    let action = actions_in_force(&project.settings, file).find(|it| it.name == name)?;
    let port = workspace
        .port_of(worktree.id())
        .and_then(|port| u16::try_from(port).ok());
    let name = display_name(workspace, worktree);
    let values = PlaceholderValues::of(project, worktree, name, port);
    Some(ActionStart {
        script: action.command,
        environment: values
            .entries()
            .map(|(placeholder, value)| (placeholder.variable().to_owned(), value))
            .collect(),
    })
}

/// The pane the action last ran in here, where it is still open.
fn action_session(workspace: &SavedWorkspace, worktree: &Path, name: &str) -> Option<SessionId> {
    workspace
        .sessions_in(worktree)
        .find(|it| it.action_name.as_deref() == Some(name))
        .map(|it| it.id)
}

/// Whether something runs in an action's tab: its own run, or what the user
/// started in the shell after it. One that cannot be read counts as busy.
fn is_occupied(session: SessionId, cx: &App) -> bool {
    if running_since(session, cx).is_some() {
        return true;
    }
    let Some(workspace) = saved_workspace(cx) else {
        return true;
    };
    let Some(window) = workspace_window(cx).and_then(|handle| handle.read(cx).ok()) else {
        return true;
    };
    let panes = window.panes().read(cx);
    if panes.has_shell(session, cx) {
        return is_shell_occupied(panes.summary(session, cx), workspace.session(session));
    }
    // A host's shell outlives the app, so one not attached yet may be busy.
    workspace
        .session(session)
        .and_then(|it| workspace.worktree(&it.worktree_id))
        .and_then(|it| workspace.project(&it.project_id))
        .is_some_and(|it| it.host.is_some())
}

fn is_shell_occupied(summary: Option<&SessionSummary>, session: Option<&TerminalSession>) -> bool {
    let state = summary.and_then(|it| it.state);
    matches!(state, Some(SessionState::Running | SessionState::Waiting))
        || agent_at_prompt(summary, session).is_some()
}

fn running_since(session: SessionId, cx: &App) -> Option<Instant> {
    let runs = cx.try_global::<ActionRuns>()?;
    runs.running_since.get(&session).copied()
}

pub(crate) fn run_state(
    name: &str,
    worktree: &WorktreeId,
    panes: &OpenPanes,
    cx: &App,
) -> ActionRunState {
    let Some(session) = saved_workspace(cx).and_then(|it| action_session(it, worktree, name))
    else {
        return ActionRunState::Idle;
    };
    let state = panes.summary(session, cx).and_then(|it| it.state);
    state_of_run(running_since(session, cx), state)
}

fn state_of_run(running_since: Option<Instant>, state: Option<SessionState>) -> ActionRunState {
    match (running_since, state) {
        (Some(since), _) => ActionRunState::Running { since },
        (None, Some(SessionState::Done)) => ActionRunState::Done,
        (None, Some(SessionState::Failed)) => ActionRunState::Failed,
        (None, Some(SessionState::Running | SessionState::Waiting) | None) => ActionRunState::Idle,
    }
}

/// What the pane opening for `session` is to run, given once.
pub(crate) fn take_pending_start(session: SessionId, cx: &mut App) -> Option<ActionStart> {
    cx.default_global::<ActionRuns>()
        .pending_starts
        .remove(&session)
}

/// What the session's daemon says of its run, which a host's keeps while the
/// app is gone.
pub(crate) fn hear_run(session: SessionId, run: Option<ActionRun>, cx: &mut App) {
    let Some(run) = run else {
        return;
    };
    let running_since = &mut cx.default_global::<ActionRuns>().running_since;
    match run {
        ActionRun::Running { age } => {
            let now = Instant::now();
            running_since
                .entry(session)
                .or_insert_with(|| now.checked_sub(age).unwrap_or(now));
        }
        ActionRun::Ended => {
            running_since.remove(&session);
        }
    }
}

pub(crate) fn forget_sessions_but(saved: &HashSet<SessionId>, cx: &mut App) {
    let runs = cx.default_global::<ActionRuns>();
    runs.pending_starts.retain(|id, _| saved.contains(id));
    runs.running_since.retain(|id, _| saved.contains(id));
}

#[cfg(test)]
mod tests;
