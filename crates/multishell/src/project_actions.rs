//! A project's actions as the app runs them: what a worktree offers, the one
//! way any of them starts, and what runs in its tab. See docs/design/actions.md.

mod editing;
mod offered;

use std::collections::{HashMap, HashSet};

use gpui::{App, Global};
use multishell_core::model::session::TerminalSession;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{ActionRun, SessionState, SessionSummary};

use crate::agent_launch::is_agent_working_in;
use crate::agents::agent_at_prompt;
use crate::alert_words::AlertWords;
use crate::alerts::alert_in_main_window;
use crate::questions::{Confirmation, confirm};
use crate::shared_settings::settings_in_file;
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace::{start_shells_of, workspace_window};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{folder_refusal, placeholder_values, select_or_alert, stage_of};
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

/// Its project's, listed even while a create or a removal has `worktree`.
pub(crate) fn actions_of(worktree: &WorktreeId, cx: &App) -> OfferedActions {
    saved_workspace(cx)
        .and_then(|workspace| workspace.project_of(worktree))
        .map(|project| OfferedActions::of(project, settings_in_file(project.id(), cx)))
        .unwrap_or_default()
}

/// No action starts while a create or a removal has the worktree.
pub(crate) fn can_run_actions_in(worktree: &WorktreeId, cx: &App) -> bool {
    !is_busy(worktree, cx)
}

fn is_busy(worktree: &WorktreeId, cx: &App) -> bool {
    stage_of(worktree, cx).is_some()
}

/// The user's pick, asked about where something still runs in the action's tab.
/// Not from inside an update of the main window.
pub(crate) fn run_action(name: &str, worktree: &WorktreeId, cx: &mut App) {
    let Some(start) = start_or_alert(name, worktree, cx) else {
        return;
    };
    match last_session(name, worktree, cx) {
        Some(session) if is_occupied(session, cx) => ask_to_restart(session, name.to_owned(), cx),
        replacing => start_in_tab(start, replacing, name, worktree, Placement::InView, cx),
    }
}

/// What a script lets its run end, as it can answer no question.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RunConsent {
    pub(crate) restart: bool,
    pub(crate) over_working_agent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RunRefusal {
    NotFound,
    NotTrusted,
    WorktreeNotReady,
    /// Its folder is missing or not answering.
    FolderRefused(AlertWords),
    TabOccupied,
    AgentWorking,
}

/// The helper's run, which leaves the user's view and keyboard where they are.
pub(crate) fn run_in_background(
    name: &str,
    worktree: &WorktreeId,
    consent: RunConsent,
    cx: &mut App,
) -> Result<(), RunRefusal> {
    let of_project = actions_of(worktree, cx);
    if !of_project
        .in_force
        .iter()
        .flatten()
        .any(|it| it.name == name)
    {
        let is_untrusted = of_project.untrusted.iter().any(|it| it == name);
        return Err(if is_untrusted {
            RunRefusal::NotTrusted
        } else {
            RunRefusal::NotFound
        });
    }
    let start = start_ready(name, worktree, cx)?;
    let replacing = last_session(name, worktree, cx);
    if let Some(session) = replacing.filter(|session| is_occupied(*session, cx)) {
        if !consent.restart {
            return Err(RunRefusal::TabOccupied);
        }
        if !consent.over_working_agent && is_agent_working_in(&[session], cx) {
            return Err(RunRefusal::AgentWorking);
        }
    }
    start_in_tab(start, replacing, name, worktree, Placement::Background, cx);
    Ok(())
}

fn start_ready(name: &str, worktree: &WorktreeId, cx: &mut App) -> Result<ActionStart, RunRefusal> {
    if is_busy(worktree, cx) {
        return Err(RunRefusal::WorktreeNotReady);
    }
    let start = start_in_force(name, worktree, cx).ok_or(RunRefusal::WorktreeNotReady)?;
    match folder_refusal(worktree, cx) {
        Some(words) => Err(RunRefusal::FolderRefused(words)),
        None => Ok(start),
    }
}

/// The user's, told where the worktree's folder is refused.
fn start_or_alert(name: &str, worktree: &WorktreeId, cx: &mut App) -> Option<ActionStart> {
    match start_ready(name, worktree, cx) {
        Ok(start) => Some(start),
        Err(RunRefusal::FolderRefused(words)) => {
            alert_in_main_window(&words, cx);
            None
        }
        Err(_) => None,
    }
}

#[derive(Clone, Copy)]
enum Placement {
    InView,
    Background,
}

/// Every start comes here with a start in force, so an untrusted file's never
/// runs. The run begins as the session's pane opens.
fn start_in_tab(
    start: ActionStart,
    replacing: Option<PaneId>,
    name: &str,
    worktree: &WorktreeId,
    placement: Placement,
    cx: &mut App,
) {
    let session = match replacing {
        Some(session) => change(cx, |store| store.replace_action_session(session)),
        None => change(cx, |store| {
            let tab = store.open_action_tab(worktree, name)?;
            Some(tab.focused_session_id)
        }),
    };
    let Some(session) = session.flatten() else {
        return;
    };
    let runs = cx.default_global::<ActionRuns>();
    runs.pending_starts.insert(session, start);
    runs.running_since.insert(session, ContinuousInstant::now());
    match placement {
        Placement::InView => {
            select_or_alert(worktree, cx);
        }
        Placement::Background => start_shells_of(worktree, cx),
    }
}

/// Asks over what still runs in the action's tab. A rename takes the question
/// down, so it is asked again under the new name.
fn ask_to_restart(session: PaneId, name: String, cx: &mut App) {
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

fn restart(session: PaneId, cx: &mut App) {
    let Some(name) = action_in_force_in(session, cx).cloned() else {
        return;
    };
    let Some(worktree) = saved_workspace(cx)
        .and_then(|it| it.session(session))
        .map(|it| it.worktree_id.clone())
    else {
        return;
    };
    let Some(start) = start_or_alert(&name, &worktree, cx) else {
        return;
    };
    start_in_tab(
        start,
        Some(session),
        &name,
        &worktree,
        Placement::InView,
        cx,
    );
}

/// The action whose tab `session` is in, while it is in force.
pub(crate) fn action_in_force_in(session: PaneId, cx: &App) -> Option<&String> {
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
    let values = placeholder_values(workspace, project, worktree);
    Some(ActionStart {
        script: action.command,
        environment: values
            .entries()
            .map(|(placeholder, value)| (placeholder.variable().to_owned(), value))
            .collect(),
    })
}

/// The pane the action last ran in here, where it is still open.
fn last_session(name: &str, worktree: &WorktreeId, cx: &App) -> Option<PaneId> {
    saved_workspace(cx)?
        .sessions_in(worktree)
        .find(|it| it.action_name.as_deref() == Some(name))
        .map(|it| it.id)
}

/// Whether something runs in an action's tab: its own run, or what the user
/// started in the shell after it. One that cannot be read counts as busy.
fn is_occupied(session: PaneId, cx: &App) -> bool {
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
    if panes.has_shell(session) {
        return is_shell_occupied(panes.summary(session), workspace.session(session));
    }
    // A host's shell outlives the app, so one not attached yet may be busy.
    workspace
        .session(session)
        .and_then(|it| workspace.project_of(&it.worktree_id))
        .is_some_and(|it| it.host.is_some())
}

fn is_shell_occupied(summary: Option<&SessionSummary>, session: Option<&TerminalSession>) -> bool {
    let state = summary.and_then(|it| it.state);
    matches!(state, Some(SessionState::Running | SessionState::Waiting))
        || agent_at_prompt(summary, session).is_some()
}

fn running_since(session: PaneId, cx: &App) -> Option<ContinuousInstant> {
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

#[cfg(test)]
mod tests;
