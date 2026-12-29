//! The projects in the sidebar: added, removed, reordered and collapsed.

mod adding;
mod fetch;
mod folder_holding;
mod picker_labels;
pub(crate) mod remote_project_sheet;
mod unavailable;

use gpui::{App, Entity, Window};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::ProjectPlacement;

use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::questions::{Confirmation, confirm};
use crate::review_comments::release_review_files;
use crate::tabs::OpenPanes;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::{agent_launch, worktrees};
#[cfg(test)]
pub(crate) use adding::ProjectNotAdded;
pub(crate) use adding::{add_project, not_added_alert, pick_and_add_project};
pub(crate) use fetch::{FetchFailure, fetch, fetch_from_menu, fetch_timed_out, is_fetching};
pub(crate) use folder_holding::{folders_of_projects, project_holding};
pub(crate) use picker_labels::project_picker_labels;
pub(crate) use remote_project_sheet::RemoteProjectSheet;
use unavailable::forget_unavailable;
pub(crate) use unavailable::{
    UnavailableProjects, clear_unreadable, is_unavailable, mark_unreadable, set_missing,
    unreadable_projects,
};

/// Its worktrees, tabs and shells go with it; nothing on disk is touched.
pub(crate) fn remove_project(id: &ProjectId, cx: &mut App) {
    worktrees::stop_in_project(id, cx);
    let closed = change(cx, |store| store.remove_project(id)).unwrap_or_default();
    release_review_files(&closed, cx);
    agent_launch::forget_first_tabs(&closed, cx);
    forget_unavailable(id, cx);
}

/// Asks first, naming what goes, the shells it closes, and what stays on disk.
pub(crate) fn ask_to_remove(
    project: &Project,
    panes: Option<&Entity<OpenPanes>>,
    window: &mut Window,
    cx: &mut App,
) {
    let id = project.id().clone();
    let live_terminals = panes.map_or(0, |panes| {
        live_terminals_closed_by_removing(&id, panes.read(cx), cx)
    });
    let words = AlertWords::new(
        t!("project-removal-title", name = project.name()),
        removal_message(live_terminals),
    );
    let answer = confirm(
        Confirmation::RemoveProject(id.clone()),
        words,
        &t!("project-removal-remove"),
        window,
        cx,
    );
    cx.spawn(async move |cx| {
        if answer.await {
            cx.update(|cx| remove_project(&id, cx));
        }
    })
    .detach();
}

/// What the removal prompt says goes and what stays; nothing on disk is touched.
pub(crate) fn removal_message(live_terminals: usize) -> String {
    let mut notes = vec![t!("project-removal-takes")];
    if live_terminals > 0 {
        notes.push(t!("removal-terminals-closed", count = live_terminals));
    }
    notes.push(t!("project-removal-nothing-on-disk"));
    notes.join(" ")
}

fn live_terminals_closed_by_removing(project: &ProjectId, panes: &OpenPanes, cx: &App) -> usize {
    saved_workspace(cx).map_or(0, |workspace| {
        worktrees_closed_by_removing(workspace, project)
            .into_iter()
            .map(|worktree| panes.live_terminals_in(worktree, cx))
            .sum()
    })
}

/// The project's worktrees whose shells close with it: one another project
/// also lists keeps them.
pub(crate) fn worktrees_closed_by_removing<'a>(
    workspace: &'a SavedWorkspace,
    project: &'a ProjectId,
) -> Vec<&'a WorktreeId> {
    workspace
        .worktrees_of(project)
        .map(|worktree| worktree.id())
        .filter(|id| {
            !workspace
                .worktrees
                .iter()
                .any(|other| other.id() == *id && other.project_id != *project)
        })
        .collect()
}

pub(crate) fn move_project(
    moving: &ProjectId,
    placement: ProjectPlacement,
    anchor: &ProjectId,
    cx: &mut App,
) {
    change(cx, |store| store.move_project(moving, placement, anchor));
}

pub(crate) fn set_expanded(id: &ProjectId, is_expanded: bool, cx: &mut App) {
    change(cx, |store| store.set_expanded(id, is_expanded));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::worktree::Worktree;

    use super::*;

    #[test]
    fn the_removal_prompt_names_the_terminals_it_closes_between_what_goes_and_what_stays() {
        assert_eq!(
            removal_message(2),
            "Takes the project and its worktrees out of the sidebar. \
             2 open terminals will be closed. \
             Nothing on disk is touched; the repository and its worktrees stay where they are."
        );
        assert!(!removal_message(0).contains("terminal"));
    }

    #[test]
    fn a_worktree_another_project_also_lists_keeps_its_terminals_when_one_is_removed() {
        let widgets = Project::new(Path::new("/code/widgets"));
        let other = Project::new(Path::new("/code/other"));
        let listed_by = |project: &Project, path: &str| {
            Worktree::new(Path::new(path), project.id().clone(), "a".to_owned())
        };
        let workspace = SavedWorkspace {
            worktrees: vec![
                listed_by(&widgets, "/code/widgets"),
                listed_by(&widgets, "/code/shared"),
                listed_by(&other, "/code/shared"),
            ],
            projects: vec![widgets.clone(), other],
            ..SavedWorkspace::default()
        };

        let closed = worktrees_closed_by_removing(&workspace, widgets.id());

        assert_eq!(closed, [&WorktreeId::new("/code/widgets")]);
    }
}
