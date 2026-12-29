//! A project's actions as the app runs them: the one way any of them starts, and asking before
//! one restarts. See docs/design/actions.md.

mod editing;
mod offered;
mod runs;

use gpui::App;
use multishell_core::model::session::TerminalSession;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_core::trimming::trimmed_of_all_whitespace;
use multishell_daemon::{SessionState, SessionSummary};

use crate::agents::{agent_at_prompt, is_agent_working_in};
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::alert_in_main_window;
use crate::dialogs::questions::{Confirmation, confirm};
use crate::shared_settings::settings_in_file;
use crate::words::t;
use crate::workspace::{WorktreePlacement, open_workspace, start_shells_of, workspace_window};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{folder_refusal, has_stage, placeholder_values, select_or_alert};
pub(crate) use editing::{remove_action, rename_action};
use offered::actions_in_force;
pub(crate) use offered::{OfferedAction, OfferedActions};
pub(crate) use runs::{
    ActionRunState, forget_run, forget_sessions_but, hear_run, is_any_action_running, run_state,
    take_pending_start,
};
use runs::{begin_run, running_since};

/// The script an action's tab starts with, and what it reads.
pub(crate) struct ActionStart {
    pub(crate) script: String,
    pub(crate) environment: Vec<(String, String)>,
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
    !has_stage(worktree, cx)
}

/// The user's pick, asked about where something still runs in the action's tab.
/// Not from inside an update of the main window.
pub(crate) fn run_action(name: &str, worktree: &WorktreeId, cx: &mut App) {
    let Some(start) = start_or_alert(name, worktree, cx) else {
        return;
    };
    match last_session(name, worktree, cx) {
        Some(session) if is_occupied(session, cx) => ask_to_restart(session, name.to_owned(), cx),
        replacing => start_in_tab(
            start,
            replacing,
            name,
            worktree,
            WorktreePlacement::InView,
            cx,
        ),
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
    start_in_tab(
        start,
        replacing,
        name,
        worktree,
        WorktreePlacement::Background,
        cx,
    );
    Ok(())
}

fn start_ready(name: &str, worktree: &WorktreeId, cx: &mut App) -> Result<ActionStart, RunRefusal> {
    if has_stage(worktree, cx) {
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

/// Every start comes here with a start in force, so an untrusted file's never
/// runs. The run begins as the session's pane opens.
fn start_in_tab(
    start: ActionStart,
    replacing: Option<PaneId>,
    name: &str,
    worktree: &WorktreeId,
    placement: WorktreePlacement,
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
    begin_run(session, start, cx);
    match placement {
        WorktreePlacement::InView => {
            select_or_alert(worktree, cx);
        }
        WorktreePlacement::Background => start_shells_of(worktree, cx),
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
                let words = AlertWords::new(
                    t!("project-action-restart-title", name = asked.as_str()),
                    t!("project-action-restart-message"),
                );
                confirm(
                    Confirmation::RestartAction(session, asked.clone()),
                    words,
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
        WorktreePlacement::InView,
        cx,
    );
}

/// The action whose tab `session` is in, while it is in force.
pub(crate) fn action_in_force_in(session: PaneId, cx: &App) -> Option<&String> {
    let workspace = saved_workspace(cx)?;
    let session = workspace.session(session)?;
    let name = session.action_name.as_ref()?;
    let project = workspace.project_of(&session.worktree_id)?;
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
        script: trimmed_of_all_whitespace(&action.command).to_owned(),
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
    let Some(window) = open_workspace(cx) else {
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

#[cfg(test)]
mod tests;
