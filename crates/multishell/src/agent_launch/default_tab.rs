//! What a tab is when nothing names it: Cmd+T, the first tab of a worktree selected, and the first
//! of one just created, which the helper may have asked to start an agent.

use std::collections::HashMap;

use gpui::{App, Global};
use multishell_core::model::project::Project;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;

use super::open_agent_tab;
use crate::shared_settings::project_in_force;
use crate::workspace::start_shells_of;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::require_folder;

/// A created worktree's first tab, as its creator asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FirstTab {
    Agent {
        id: String,
        task: Option<String>,
    },
    /// The sheet's agent switch turned off, whatever the create settings say.
    Shell,
    BySettings,
}

/// Until the worktree's setup has run, as the tab opens after it.
#[derive(Default)]
struct FirstTabs(HashMap<WorktreeId, FirstTab>);

impl Global for FirstTabs {}

pub(crate) fn expect_first_tab(worktree: &WorktreeId, first: FirstTab, cx: &mut App) {
    cx.default_global::<FirstTabs>()
        .0
        .insert(worktree.clone(), first);
}

/// Of worktrees gone from the store: one made again at the path starts afresh.
pub(crate) fn forget_first_tabs(worktrees: &[WorktreeId], cx: &mut App) {
    if cx.has_global::<FirstTabs>() {
        let expected = &mut cx.global_mut::<FirstTabs>().0;
        expected.retain(|worktree, _| !worktrees.contains(worktree));
    }
}

/// The created worktree's first tab once its post-create hook has run, out of view too: an agent
/// asked for beside no other terminal, or the create settings' in a worktree with no tab at all.
pub(crate) fn open_held_back_tab(worktree: &WorktreeId, cx: &mut App) {
    let Some(first) = cx.default_global::<FirstTabs>().0.remove(worktree) else {
        return;
    };
    let opens = saved_workspace(cx).is_some_and(|workspace| {
        let project = project_in_force_of(workspace, worktree, cx);
        opens_once_created(workspace, project.as_ref(), worktree, &first)
    });
    if opens && require_folder(worktree, cx) {
        open_tab_as(worktree, Opening::Created(first), cx);
        start_shells_of(worktree, cx);
    }
}

fn opens_once_created(
    workspace: &SavedWorkspace,
    project: Option<&Project>,
    worktree: &WorktreeId,
    first: &FirstTab,
) -> bool {
    match first {
        FirstTab::Agent { .. } => workspace.tabs_in(worktree).next().is_none(),
        FirstTab::Shell | FirstTab::BySettings => {
            has_no_tab(workspace, worktree)
                && project
                    .and_then(|it| it.settings.opens_terminal_on_create)
                    .unwrap_or(workspace.opens_terminal_on_create)
        }
    }
}

/// Whether a turn to the worktree gives it a tab, as the settings say for one with none.
pub(crate) fn opens_tab_once_selected(worktree: &WorktreeId, cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|workspace| {
        let project = project_in_force_of(workspace, worktree, cx);
        opens_once_selected(workspace, project.as_ref(), worktree)
    })
}

fn opens_once_selected(
    workspace: &SavedWorkspace,
    project: Option<&Project>,
    worktree: &WorktreeId,
) -> bool {
    has_no_tab(workspace, worktree)
        && project
            .and_then(|it| it.settings.opens_terminal_on_select)
            .unwrap_or(workspace.opens_terminal_on_select)
}

/// Of any kind, a file's too.
fn has_no_tab(workspace: &SavedWorkspace, worktree: &WorktreeId) -> bool {
    workspace.tabs_in(worktree).next().is_none() && workspace.groups_in(worktree).next().is_none()
}

/// Cmd+T's and a selected worktree's first: the agent where auto-start is
/// on, else a shell; a created worktree's first goes as its creator asked.
pub(crate) fn open_default_tab(worktree: &WorktreeId, cx: &mut App) {
    let opening = match cx.default_global::<FirstTabs>().0.remove(worktree) {
        Some(first) => Opening::Created(first),
        None => Opening::Plain,
    };
    open_tab_as(worktree, opening, cx);
}

enum Opening {
    Plain,
    Created(FirstTab),
}

fn open_tab_as(worktree: &WorktreeId, opening: Opening, cx: &mut App) {
    let agent = saved_workspace(cx).and_then(|workspace| {
        default_agent(
            workspace,
            &project_in_force_of(workspace, worktree, cx)?,
            opening,
        )
    });
    match agent {
        Some((id, task)) => {
            open_agent_tab(worktree, None, &id, task.as_deref(), cx);
        }
        None => {
            change(cx, |store| store.open_tab(worktree, None, None));
        }
    }
}

fn project_in_force_of(
    workspace: &SavedWorkspace,
    worktree: &WorktreeId,
    cx: &App,
) -> Option<Project> {
    let project = workspace.project_of(worktree)?;
    Some(project_in_force(project, cx))
}

/// The agent and task the tab starts, `None` for a shell.
fn default_agent(
    workspace: &SavedWorkspace,
    project: &Project,
    opening: Opening,
) -> Option<(String, Option<String>)> {
    let starts_agent = match opening {
        Opening::Created(FirstTab::Agent { id, task }) => return Some((id, task)),
        Opening::Created(FirstTab::Shell) => return None,
        Opening::Created(FirstTab::BySettings) => workspace.auto_starts_agent_on_create(project),
        Opening::Plain => workspace.auto_starts_agent(project),
    };
    let id = workspace
        .effective_agent_id(project)
        .filter(|_| starts_agent)?;
    Some((id.to_owned(), None))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::tabs::TabGroup;

    use super::*;

    fn workspace() -> (SavedWorkspace, Project) {
        let project = Project::new(Path::new("/repos/demo"));
        let workspace = SavedWorkspace {
            projects: vec![project.clone()],
            preferred_agent_id: Some("codex".to_owned()),
            ..SavedWorkspace::default()
        };
        (workspace, project)
    }

    #[test]
    fn a_projects_own_choice_of_a_first_tab_wins_over_the_global_one_on_select_and_on_create() {
        let (mut workspace, mut project) = workspace();
        let worktree = WorktreeId::new("/repos/demo");
        for global in [true, false] {
            workspace.opens_terminal_on_select = global;
            workspace.opens_terminal_on_create = !global;
            for own in [None, Some(true), Some(false)] {
                project.settings.opens_terminal_on_select = own;
                project.settings.opens_terminal_on_create = own;
                let selected = opens_once_selected(&workspace, Some(&project), &worktree);
                let created =
                    opens_once_created(&workspace, Some(&project), &worktree, &FirstTab::Shell);
                assert_eq!(selected, own.unwrap_or(global), "{global} {own:?}");
                assert_eq!(created, own.unwrap_or(!global), "{global} {own:?}");
            }
        }
    }

    #[test]
    fn a_worktree_with_a_file_open_gets_no_shell_but_the_agent_its_creator_asked_for() {
        let (mut workspace, project) = workspace();
        let worktree = WorktreeId::new("/repos/demo");
        workspace.opens_terminal_on_select = true;
        workspace.opens_terminal_on_create = true;
        workspace.tab_groups = vec![TabGroup::new(worktree.clone())];
        let asked = FirstTab::Agent {
            id: "claude".to_owned(),
            task: None,
        };
        let created =
            |first: &FirstTab| opens_once_created(&workspace, Some(&project), &worktree, first);

        assert!(!opens_once_selected(&workspace, Some(&project), &worktree));
        assert!(!created(&FirstTab::BySettings));
        assert!(created(&asked));
    }

    #[test]
    fn a_new_tab_starts_the_preferred_agent_only_where_auto_start_is_on() {
        let (mut workspace, project) = workspace();
        assert_eq!(default_agent(&workspace, &project, Opening::Plain), None);

        workspace.auto_starts_agent = true;

        assert_eq!(
            default_agent(&workspace, &project, Opening::Plain),
            Some(("codex".to_owned(), None))
        );
    }

    #[test]
    fn a_created_worktree_follows_the_create_setting_not_the_tab_one() {
        let (mut workspace, project) = workspace();
        workspace.auto_starts_agent = true;
        let created = || Opening::Created(FirstTab::BySettings);
        assert_eq!(default_agent(&workspace, &project, created()), None);

        workspace.auto_starts_agent_on_create = true;

        assert_eq!(
            default_agent(&workspace, &project, created()),
            Some(("codex".to_owned(), None))
        );
    }

    #[test]
    fn a_shell_its_creator_asked_for_starts_no_agent_whatever_the_settings() {
        let (mut workspace, project) = workspace();
        workspace.auto_starts_agent_on_create = true;

        let asked = Opening::Created(FirstTab::Shell);

        assert_eq!(default_agent(&workspace, &project, asked), None);
    }

    #[test]
    fn an_agent_its_creator_asked_for_starts_with_its_task_whatever_the_settings() {
        let (workspace, project) = workspace();
        let asked = Opening::Created(FirstTab::Agent {
            id: "claude".to_owned(),
            task: Some("Fix it".to_owned()),
        });

        assert_eq!(
            default_agent(&workspace, &project, asked),
            Some(("claude".to_owned(), Some("Fix it".to_owned())))
        );
    }

    #[test]
    fn no_preferred_agent_leaves_a_shell_though_auto_start_is_on() {
        let (mut workspace, project) = workspace();
        workspace.preferred_agent_id = None;
        workspace.auto_starts_agent = true;

        assert_eq!(default_agent(&workspace, &project, Opening::Plain), None);
    }
}
