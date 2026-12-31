//! What a request names, found in the saved workspace, and the refusals several requests share.

use gpui::{App, Context, Window};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::tabs::{TabId, TabRef, TerminalTab};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{
    ControlRefusal, PaneProgramOrder, ProjectControlId, WorktreeControlId, control_id,
};
use uuid::Uuid;

use crate::agent_launch;
use crate::agents::is_agent_working_in;
use crate::workspace::{
    Workspace, uncovered_selected_worktree, with_open_workspace, workspace_window,
};
use crate::workspace_state::saved_workspace;
use crate::worktrees::{folder_refusal, stage_of, worktree_with_control_id};

pub(super) fn named_project<'a>(
    id: &ProjectControlId,
    cx: &'a App,
) -> Result<&'a Project, ControlRefusal> {
    let mut projects = saved_workspace(cx).into_iter().flat_map(|it| &it.projects);
    projects
        .find(|project| control_id::project(project.id()) == *id)
        .ok_or_else(|| ControlRefusal::NoProject { id: id.to_owned() })
}

pub(super) fn named_project_id(
    id: &ProjectControlId,
    cx: &App,
) -> Result<ProjectId, ControlRefusal> {
    named_project(id, cx).map(|project| project.id().clone())
}

pub(super) fn named_worktree<'a>(
    id: &WorktreeControlId,
    cx: &'a App,
) -> Result<&'a Worktree, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| worktree_with_control_id(workspace, id))
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.to_owned() })
}

pub(super) fn named_worktree_id(
    id: &WorktreeControlId,
    cx: &App,
) -> Result<WorktreeId, ControlRefusal> {
    named_worktree(id, cx).map(|worktree| worktree.id().clone())
}

pub(super) fn named_worktree_or_in_view(
    id: Option<&WorktreeControlId>,
    cx: &App,
) -> Result<WorktreeId, ControlRefusal> {
    match id {
        Some(id) => named_worktree_id(id, cx),
        None => uncovered_selected_worktree(cx)
            .cloned()
            .ok_or(ControlRefusal::NothingInView {}),
    }
}

/// Refused where it is mid-stage or its folder is not there.
pub(super) fn named_worktree_ready_for_a_tab(
    id: &WorktreeControlId,
    cx: &mut App,
) -> Result<WorktreeId, ControlRefusal> {
    let worktree = named_worktree_id(id, cx)?;
    refuse_staged(&worktree, cx)?;
    refuse_missing_folder(&worktree, cx)?;
    Ok(worktree)
}

pub(super) fn named_pane(id: Uuid, cx: &App) -> Result<PaneId, ControlRefusal> {
    let pane = PaneId::from_uuid(id);
    saved_workspace(cx)
        .and_then(|workspace| workspace.tab_owning(pane))
        .map(|_| pane)
        .ok_or(ControlRefusal::NoPane { id })
}

/// Refused for a tab of another kind, which has no panes and no title of its own to set.
pub(super) fn named_terminal_tab(id: Uuid, cx: &App) -> Result<&TerminalTab, ControlRefusal> {
    saved_workspace(cx)
        .ok_or(ControlRefusal::NoTab { id })
        .and_then(|workspace| named_terminal_tab_in(workspace, id))
}

pub(super) fn named_terminal_tab_in(
    workspace: &SavedWorkspace,
    id: Uuid,
) -> Result<&TerminalTab, ControlRefusal> {
    match workspace.tab_ref(TabId::from_uuid(id)) {
        Some(TabRef::Terminal(tab)) => Ok(tab),
        Some(TabRef::File(_)) => Err(ControlRefusal::TabShowsAFile { id }),
        Some(TabRef::AllChanges(_)) => Err(ControlRefusal::TabShowsAllChanges { id }),
        None => Err(ControlRefusal::NoTab { id }),
    }
}

/// The agent a new tab or pane starts: a command wins over an agent; an agent
/// named or a task alone starts one.
pub(super) fn requested_agent(
    program: &PaneProgramOrder,
    worktree: &WorktreeId,
    cx: &App,
) -> Result<Option<String>, ControlRefusal> {
    if program.command.is_some() {
        return Ok(None);
    }
    agent_launch::agent_to_start(
        program.agent_id.as_deref(),
        program.task.as_deref(),
        agent_launch::preferred_agent(worktree, cx).as_deref(),
        agent_launch::agents_of_worktree(worktree, cx),
    )
}

/// What `act` answers of the main window, refused where none is open.
pub(super) fn in_main_window<R>(
    cx: &mut App,
    act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
) -> Result<R, ControlRefusal> {
    with_open_workspace(cx, act).ok_or(ControlRefusal::NoWindow {})
}

pub(super) fn require_main_window(cx: &App) -> Result<(), ControlRefusal> {
    workspace_window(cx)
        .map(|_| ())
        .ok_or(ControlRefusal::NoWindow {})
}

pub(super) fn no_setting(key: &str) -> ControlRefusal {
    ControlRefusal::NoSetting {
        key: key.to_owned(),
    }
}

pub(super) fn invalid_value(key: &str, value: impl Into<String>) -> ControlRefusal {
    ControlRefusal::InvalidValue {
        key: key.to_owned(),
        value: value.into(),
    }
}

pub(super) fn refuse_staged(worktree: &WorktreeId, cx: &App) -> Result<(), ControlRefusal> {
    match stage_of(worktree, cx) {
        Some(_) => Err(not_ready(worktree)),
        None => Ok(()),
    }
}

pub(super) fn not_ready(worktree: &WorktreeId) -> ControlRefusal {
    ControlRefusal::WorktreeNotReady {
        id: control_id::worktree(worktree),
    }
}

pub(super) fn refuse_missing_folder(
    worktree: &WorktreeId,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    match folder_refusal(worktree, cx) {
        Some(words) => Err(words.into()),
        None => Ok(()),
    }
}

/// Refused rather than asked: nobody at the command line sees a dialog, which would stand until
/// someone clicked it.
pub(super) fn refuse_working_agent(
    panes: &[PaneId],
    force: bool,
    cx: &App,
) -> Result<(), ControlRefusal> {
    match !force && is_agent_working_in(panes, cx) {
        true => Err(ControlRefusal::AgentWorking {}),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn the_helper_is_refused_a_project_not_in_the_sidebar_and_given_one_that_is() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);

        cx.update(|cx| {
            let listed = saved_workspace(cx).unwrap().projects[0].id();
            let named = named_project(&control_id::project(listed), cx);
            assert_eq!(named.map(Project::id), Ok(listed));
            assert_eq!(
                named_project(&"p-00000000".into(), cx).map(Project::id),
                Err(ControlRefusal::NoProject {
                    id: "p-00000000".into()
                })
            );
        });
    }
}
