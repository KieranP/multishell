//! The projects in the sidebar: added from a folder git names a repository,
//! removed, reordered and collapsed, and which of them are missing from disk.

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{App, Global, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::FolderKind;
use multishell_daemon::control::control_id;
use serde_json::{Value, json};

use crate::hosts::Hosts;
use crate::workspace_state::change;
use crate::worktrees;

/// Projects whose folder is not there, drawn dimmed. The daemon's watch
/// says when one goes or comes back.
#[derive(Default)]
struct MissingProjects(BTreeSet<ProjectId>);

impl Global for MissingProjects {}

pub(crate) fn is_missing(id: &ProjectId, cx: &App) -> bool {
    cx.try_global::<MissingProjects>()
        .is_some_and(|missing| missing.0.contains(id))
}

/// Whether the project came back from missing.
pub(crate) fn set_missing(id: &ProjectId, is_missing: bool, cx: &mut App) -> bool {
    if !cx.has_global::<MissingProjects>() {
        cx.set_global(MissingProjects::default());
    }
    let missing = &mut cx.global_mut::<MissingProjects>().0;
    if is_missing {
        missing.insert(id.clone());
        false
    } else {
        missing.remove(id)
    }
}

/// Adds the repository holding `folder` under its main worktree, so a subfolder
/// or linked worktree names the same project, then lists its worktrees and
/// selects its own checkout; `None` where git names none.
pub(crate) fn add_project(folder: PathBuf, cx: &mut App) -> Task<Option<ProjectId>> {
    let client = Hosts::local(cx);
    cx.spawn(async move |cx| {
        let kind = client?.folder_kind(folder).await.ok()?;
        let FolderKind::Repository { main_worktree } = kind else {
            return None;
        };
        let id = Project::new(&main_worktree).id().clone();
        let listing = cx.update(|cx| {
            change(cx, |store| store.add_project(&main_worktree));
            forget_missing(&id, cx);
            worktrees::refresh_project(id.clone(), cx)
        });
        listing.await;
        cx.update(|cx| worktrees::select_main_worktree(&id, cx));
        Some(id)
    })
}

/// Its worktrees, tabs and shells go with it; nothing on disk is touched.
pub(crate) fn remove_project(id: &ProjectId, cx: &mut App) {
    change(cx, |store| store.remove_project(id));
    forget_missing(id, cx);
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

fn forget_missing(id: &ProjectId, cx: &mut App) {
    if cx.has_global::<MissingProjects>() {
        cx.global_mut::<MissingProjects>().0.remove(id);
    }
}

/// `projects list`'s answer, as the Swift app printed it.
pub(crate) fn project_list(workspace: &SavedWorkspace, cx: &App) -> Value {
    let missing = cx
        .try_global::<MissingProjects>()
        .map(|missing| missing.0.clone())
        .unwrap_or_default();
    project_entries(workspace, &missing)
}

fn project_entries(workspace: &SavedWorkspace, missing: &BTreeSet<ProjectId>) -> Value {
    let entries: Vec<Value> = workspace
        .projects
        .iter()
        .map(|project| {
            let path = project.id().display().to_string();
            json!({
                "id": control_id::project(&path),
                "isMissing": missing.contains(project.id()),
                "name": project.name(),
                "path": path,
                "worktreeCount": workspace.worktrees_of(project.id()).count(),
            })
        })
        .collect();
    Value::Array(entries)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::worktree::Worktree;
    use multishell_daemon::control::pretty_json;

    use super::*;

    #[test]
    fn each_project_is_listed_with_its_id_name_path_worktree_count_and_whether_it_is_missing() {
        let widgets = Project::new(Path::new("/code/widgets"));
        let gone = Project::new(Path::new("/code/gone"));
        let worktree = Worktree::new(
            Path::new("/code/widgets"),
            widgets.id().clone(),
            "a".to_owned(),
        );
        let workspace = SavedWorkspace {
            projects: vec![widgets, gone.clone()],
            worktrees: vec![worktree],
            ..SavedWorkspace::default()
        };

        let listed = project_entries(&workspace, &BTreeSet::from([gone.id().clone()]));

        assert_eq!(
            pretty_json(&listed).unwrap(),
            format!(
                "[\n  {{\n    \"id\" : \"{}\",\n    \"isMissing\" : false,\n    \
                 \"name\" : \"widgets\",\n    \"path\" : \"/code/widgets\",\n    \
                 \"worktreeCount\" : 1\n  }},\n  {{\n    \"id\" : \"{}\",\n    \
                 \"isMissing\" : true,\n    \"name\" : \"gone\",\n    \
                 \"path\" : \"/code/gone\",\n    \"worktreeCount\" : 0\n  }}\n]",
                control_id::project("/code/widgets"),
                control_id::project("/code/gone"),
            )
        );
    }
}
