//! The projects in the sidebar: added from a folder git names a repository,
//! removed, reordered and collapsed, and which of them are missing from disk.

mod fetch;
mod remote_project_sheet;

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{App, AsyncApp, Global, Task};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::control_id;
use multishell_daemon::{Client, ClientError, FolderKind, RequestFailure};
use serde_json::{Value, json};

use crate::alert_words::{AlertWords, git_not_found};
use crate::hosts::{HostState, Hosts};
use crate::review_comments::release_review_files;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees;
pub(crate) use fetch::{FetchFailure, fetch, fetch_from_menu, is_fetching};
pub(crate) use remote_project_sheet::{RemoteProjectSheet, RemoteProjectSheetEvent};

/// Projects drawn dimmed: those whose folder is not there, as the daemon's
/// watch says, and those git could not list when last asked.
#[derive(Default)]
pub(crate) struct MissingProjects {
    gone: BTreeSet<ProjectId>,
    unreadable: BTreeSet<ProjectId>,
}

impl MissingProjects {
    fn contains(&self, id: &ProjectId) -> bool {
        self.gone.contains(id) || self.unreadable.contains(id)
    }
}

impl Global for MissingProjects {}

pub(crate) fn is_missing(id: &ProjectId, cx: &App) -> bool {
    cx.try_global::<MissingProjects>()
        .is_some_and(|missing| missing.contains(id))
}

pub(crate) fn unreadable_projects(cx: &App) -> BTreeSet<ProjectId> {
    cx.try_global::<MissingProjects>()
        .map(|missing| missing.unreadable.clone())
        .unwrap_or_default()
}

/// Whether the project came back from missing.
pub(crate) fn set_missing(id: &ProjectId, is_missing: bool, cx: &mut App) -> bool {
    let gone = &mut cx.default_global::<MissingProjects>().gone;
    if is_missing {
        gone.insert(id.clone());
        false
    } else {
        gone.remove(id)
    }
}

/// Whether that is news, which the user is told once.
pub(crate) fn mark_unreadable(id: &ProjectId, cx: &mut App) -> bool {
    let is_news = cx
        .default_global::<MissingProjects>()
        .unreadable
        .insert(id.clone());
    cx.refresh_windows();
    is_news
}

/// git listed it, or the user asked for an answer again.
pub(crate) fn clear_unreadable(id: &ProjectId, cx: &mut App) {
    if unreadable_projects(cx).contains(id) {
        cx.default_global::<MissingProjects>().unreadable.remove(id);
        cx.refresh_windows();
    }
}

/// Why a project was not added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectNotAdded {
    /// The host could not be reached, in ssh's or the host's words where it
    /// said why, or its connection dropped mid-add.
    HostAway(Option<String>),
    NotARepository,
    /// The host has no git to ask.
    NoGit,
    /// The path is a project on another host already; `None` is this machine.
    OnAnotherHost(Option<HostName>),
}

/// Adds the repository holding `folder` on `host` under its main worktree, so
/// a subfolder or linked worktree names one project. What is selected stays.
pub(crate) fn add_project(
    folder: PathBuf,
    host: Option<HostName>,
    cx: &mut App,
) -> Task<Result<ProjectId, ProjectNotAdded>> {
    if let Some(host) = &host {
        Hosts::begin_adding(host, cx);
    }
    let connecting = Hosts::when_connected(host.as_deref(), true, cx);
    cx.spawn(async move |cx| {
        let added = match connecting.await {
            Some(client) => add_through(&client, folder, host.clone(), cx).await,
            None => Err(ProjectNotAdded::HostAway(
                cx.update(|cx| unreachable_reason(host.as_deref(), cx)),
            )),
        };
        if let Some(host) = &host {
            cx.update(|cx| Hosts::end_adding(host, cx));
        }
        added
    })
}

async fn add_through(
    client: &Client,
    folder: PathBuf,
    host: Option<HostName>,
    cx: &mut AsyncApp,
) -> Result<ProjectId, ProjectNotAdded> {
    let kind = match client.folder_kind(folder).await {
        Ok(kind) => kind,
        Err(ClientError::Disconnected) => return Err(ProjectNotAdded::HostAway(None)),
        Err(ClientError::Refused(RequestFailure::NoGit)) => return Err(ProjectNotAdded::NoGit),
        Err(_) => return Err(ProjectNotAdded::NotARepository),
    };
    let FolderKind::Repository { main_worktree } = kind else {
        return Err(ProjectNotAdded::NotARepository);
    };
    let id = Project::new(&main_worktree).id().clone();
    let listing = cx.update(|cx| {
        change(cx, |store| {
            store.add_project(&main_worktree, host.as_deref())
        });
        let owner = saved_workspace(cx)
            .and_then(|workspace| workspace.project(&id))
            .map(|project| project.host.clone());
        if let Some(other) = owner.filter(|owner| *owner != host) {
            return Err(ProjectNotAdded::OnAnotherHost(other));
        }
        forget_missing(&id, cx);
        Ok(worktrees::refresh_project(id.clone(), cx))
    })?;
    listing.await;
    Ok(id)
}

/// An add reads it before letting go of a host no project names.
pub(crate) fn unreachable_reason(host: Option<&str>, cx: &App) -> Option<String> {
    match Hosts::state_of(host?, cx)? {
        HostState::Unreachable(reason) => Some(reason),
        _ => None,
    }
}

/// The alert's title and message for an add of `path` on `host` that failed.
pub(crate) fn not_added_alert(
    refusal: &ProjectNotAdded,
    path: &str,
    host: Option<&str>,
) -> (String, String) {
    match (refusal, host) {
        (ProjectNotAdded::NoGit, host) => {
            let AlertWords { title, message } = git_not_found(host);
            (title, message)
        }
        (ProjectNotAdded::HostAway(reason), Some(host)) => (
            t!("error-host-unreachable-title", host = host),
            reason
                .clone()
                .unwrap_or_else(|| t!("error-host-dropped", path = path, host = host)),
        ),
        (ProjectNotAdded::NotARepository, Some(host)) => (
            t!("error-not-a-repository-title"),
            t!("error-not-a-repository-on-host", path = path, host = host),
        ),
        (ProjectNotAdded::HostAway(_) | ProjectNotAdded::NotARepository, None) => (
            t!("error-not-a-repository-title"),
            t!("error-not-a-repository-message", path = path),
        ),
        (ProjectNotAdded::OnAnotherHost(Some(other)), _) => (
            t!("error-project-not-added-title"),
            t!(
                "error-project-on-another-host",
                path = path,
                host = other.as_str()
            ),
        ),
        (ProjectNotAdded::OnAnotherHost(None), _) => (
            t!("error-project-not-added-title"),
            t!("error-project-on-this-computer", path = path),
        ),
    }
}

/// Its worktrees, tabs and shells go with it; nothing on disk is touched.
pub(crate) fn remove_project(id: &ProjectId, cx: &mut App) {
    worktrees::stop_in_project(id, cx);
    let closed = change(cx, |store| store.remove_project(id)).unwrap_or_default();
    release_review_files(&closed, cx);
    forget_missing(id, cx);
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

fn forget_missing(id: &ProjectId, cx: &mut App) {
    if cx.has_global::<MissingProjects>() {
        let missing = cx.global_mut::<MissingProjects>();
        missing.gone.remove(id);
        missing.unreadable.remove(id);
    }
}

/// `projects list`'s answer, as the Swift app printed it.
pub(crate) fn project_list(workspace: &SavedWorkspace, cx: &App) -> Value {
    project_entries(workspace, |project| is_missing(project, cx))
}

fn project_entries(workspace: &SavedWorkspace, is_missing: impl Fn(&ProjectId) -> bool) -> Value {
    let entries: Vec<Value> = workspace
        .projects
        .iter()
        .map(|project| {
            let path = project.id().display().to_string();
            let mut entry = json!({
                "id": control_id::project(&path),
                "isMissing": is_missing(project.id()),
                "name": project.name(),
                "path": path,
                "worktreeCount": workspace.worktrees_of(project.id()).count(),
            });
            if let Some(host) = &project.host {
                entry["host"] = json!(host);
            }
            entry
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
    use crate::scratch_project::git;

    #[test]
    fn adding_a_project_leaves_the_selection_as_it_was() {
        let mut scratch = crate::scratch_project::scratch();
        let other = scratch.root.join("other");
        std::fs::create_dir(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        let selected = |cx: &gpui::TestAppContext| {
            cx.read(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
        };
        assert_eq!(selected(&scratch.cx), None);

        let adding = scratch.cx.update(|cx| add_project(other.clone(), None, cx));
        assert_eq!(scratch.finish(adding), Ok(other.clone()));

        let workspace = scratch.cx.read(|cx| saved_workspace(cx).unwrap().clone());
        assert_eq!(workspace.worktrees_of(&other).count(), 1);
        assert_eq!(selected(&scratch.cx), None);
    }

    #[test]
    fn an_add_refused_for_a_project_on_another_host_names_that_host_not_a_missing_repository() {
        let refusal = ProjectNotAdded::OnAnotherHost(Some("build-box".to_owned()));

        let (title, message) = not_added_alert(&refusal, "/srv/api", Some("other-box"));

        assert_ne!(title, t!("error-not-a-repository-title"));
        assert!(message.contains("build-box"), "{message}");
    }

    #[test]
    fn an_add_whose_connection_dropped_says_so_unless_the_host_said_why() {
        let (title, message) =
            not_added_alert(&ProjectNotAdded::HostAway(None), "/srv/api", Some("box"));
        assert_eq!(title, t!("error-host-unreachable-title", host = "box"));
        assert_eq!(
            message,
            t!("error-host-dropped", path = "/srv/api", host = "box")
        );

        let said = "ssh: Connection refused".to_owned();
        let refusal = ProjectNotAdded::HostAway(Some(said.clone()));
        let (_, message) = not_added_alert(&refusal, "/srv/api", Some("box"));
        assert_eq!(message, said);
    }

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

        assert_eq!(closed, [Path::new("/code/widgets")]);
    }

    #[test]
    fn a_project_on_another_host_is_listed_with_its_host_and_one_here_without() {
        let mut remote = Project::new(Path::new("/srv/api"));
        remote.host = Some("build-box".to_owned());
        let workspace = SavedWorkspace {
            projects: vec![remote, Project::new(Path::new("/code/site"))],
            ..SavedWorkspace::default()
        };

        let listed = project_entries(&workspace, |_| false);

        assert_eq!(listed[0]["host"], json!("build-box"));
        assert!(listed[1].get("host").is_none());
    }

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

        let listed = project_entries(&workspace, |project| project == gone.id());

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
