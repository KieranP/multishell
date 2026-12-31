//! Adding a project from a folder on this machine or a host, under the main worktree git names,
//! and what an alert says where it was not.

use std::path::PathBuf;

use gpui::{App, AsyncApp, PathPromptOptions, Task, Window};
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_daemon::{Client, ClientError, RequestFailure};
use multishell_git::FolderKind;
use multishell_ui::components::pointer_exit::pointer_left_for_a_system_window;

use super::unavailable::forget_unavailable;
use crate::app::log_error;
use crate::dialogs::alert_words::{
    AlertWords, git_not_found, host_unreachable, something_went_wrong,
};
use crate::dialogs::alerts::show_alert;
use crate::hosts::{Hosts, WhenUnreachable};
use crate::words::t;
use crate::workspace_state::{change, listed_project};
use crate::worktrees;

/// The folder picker, then the repository holding the folder picked; a folder in none is said so
/// in an alert.
pub(crate) fn pick_and_add_project(window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(t!("sidebar-new-project", keys = "").into()),
    });
    pointer_left_for_a_system_window(window, cx);
    window
        .spawn(cx, async move |cx| {
            let folder = match picked.await.map(picked_folder) {
                Ok(Ok(Some(folder))) => folder,
                Ok(Err(words)) => {
                    let _closed = cx.update(|window, cx| drop(show_alert(&words, window, cx)));
                    return;
                }
                _ => return,
            };
            let Ok(adding) = cx.update(|_, cx| add_project(folder.clone(), None, cx)) else {
                return;
            };
            let Err(refusal) = adding.await else {
                return;
            };
            let _closed = cx.update(|window, cx| {
                let path = folder.display().to_string();
                let words = not_added_alert(&refusal, &path, None);
                drop(show_alert(&words, window, cx));
            });
        })
        .detach();
}

/// The folder the picker was closed with, `None` where it was cancelled, or why it did not open:
/// a Linux desktop may have no portal to show one.
fn picked_folder(
    answer: gpui::Result<Option<Vec<PathBuf>>>,
) -> Result<Option<PathBuf>, AlertWords> {
    match answer {
        Ok(folders) => Ok(folders.and_then(|folders| folders.into_iter().next())),
        Err(error) => {
            log_error("opening the folder picker", &error);
            Err(something_went_wrong(error.to_string()))
        }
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
        Hosts::begin_work_on(host, cx);
    }
    let connecting = Hosts::when_connected(host.as_deref(), WhenUnreachable::GiveUp, cx);
    cx.spawn(async move |cx| {
        let added = match connecting.await {
            Some(client) => add_through(&client, folder, host.clone(), cx).await,
            None => {
                Err(ProjectNotAdded::HostAway(cx.update(|cx| {
                    Hosts::unreachable_reason(host.as_deref(), cx)
                })))
            }
        };
        if let Some(host) = &host {
            cx.update(|cx| Hosts::end_work_on(host, cx));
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
    let FolderKind::Repository { main_worktree, .. } = kind else {
        return Err(ProjectNotAdded::NotARepository);
    };
    let id = Project::new(&main_worktree).id().clone();
    let listing = cx.update(|cx| {
        change(cx, |store| {
            store.add_project(&main_worktree, host.as_deref())
        });
        let owner = listed_project(&id, cx).map(|project| project.host.clone());
        if let Some(other) = owner.filter(|owner| *owner != host) {
            return Err(ProjectNotAdded::OnAnotherHost(other));
        }
        forget_unavailable(&id, cx);
        Ok(worktrees::refresh_project(id.clone(), cx))
    })?;
    listing.await;
    Ok(id)
}

/// The alert for an add of `path` on `host` that failed.
pub(crate) fn not_added_alert(
    refusal: &ProjectNotAdded,
    path: &str,
    host: Option<&str>,
) -> AlertWords {
    match (refusal, host) {
        (ProjectNotAdded::NoGit, host) => git_not_found(host),
        (ProjectNotAdded::HostAway(reason), Some(host)) => host_unreachable(
            host,
            reason
                .clone()
                .unwrap_or_else(|| t!("error-host-dropped", path = path, host = host)),
        ),
        (ProjectNotAdded::NotARepository, Some(host)) => AlertWords::new(
            t!("error-not-a-repository-title"),
            t!("error-not-a-repository-on-host", path = path, host = host),
        ),
        (ProjectNotAdded::HostAway(_), None) => {
            something_went_wrong(ClientError::Disconnected.to_string())
        }
        (ProjectNotAdded::NotARepository, None) => AlertWords::new(
            t!("error-not-a-repository-title"),
            t!("error-not-a-repository-message", path = path),
        ),
        (ProjectNotAdded::OnAnotherHost(Some(other)), _) => AlertWords::new(
            t!("error-project-not-added-title"),
            t!(
                "error-project-on-another-host",
                path = path,
                host = other.as_str()
            ),
        ),
        (ProjectNotAdded::OnAnotherHost(None), _) => AlertWords::new(
            t!("error-project-not-added-title"),
            t!("error-project-on-this-computer", path = path),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::scratch_project::git;
    use crate::workspace_state::saved_workspace;

    #[test]
    fn a_folder_picker_that_does_not_open_says_why_and_a_cancelled_one_nothing() {
        let no_portal = "Couldn't open file picker due to missing portal";
        let refused = picked_folder(Err(std::io::Error::other(no_portal).into()));
        let picked = picked_folder(Ok(Some(vec!["/repos/widgets".into()])));

        assert_eq!(refused, Err(something_went_wrong(no_portal.to_owned())));
        assert_eq!(picked, Ok(Some(PathBuf::from("/repos/widgets"))));
        assert_eq!(picked_folder(Ok(None)), Ok(None));
    }

    #[test]
    fn adding_a_project_leaves_the_selection_as_it_was() {
        let mut scratch = crate::test_support::scratch_project::scratch();
        let other = ProjectId::new(scratch.root.join("other"));
        std::fs::create_dir(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        let selected = |cx: &gpui::TestAppContext| {
            cx.read(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
        };
        assert_eq!(selected(&scratch.cx), None);

        let adding = scratch
            .cx
            .update(|cx| add_project(other.to_path_buf(), None, cx));
        assert_eq!(scratch.finish(adding), Ok(other.clone()));

        let workspace = scratch.cx.read(|cx| saved_workspace(cx).unwrap().clone());
        assert_eq!(workspace.worktrees_of(&other).count(), 1);
        assert_eq!(selected(&scratch.cx), None);
    }

    #[test]
    fn an_add_refused_for_a_project_on_another_host_names_that_host_not_a_missing_repository() {
        let refusal = ProjectNotAdded::OnAnotherHost(Some("build-box".to_owned()));

        let AlertWords { title, message } =
            not_added_alert(&refusal, "/srv/api", Some("other-box"));

        assert_ne!(title, t!("error-not-a-repository-title"));
        assert!(message.contains("build-box"), "{message}");
    }

    #[test]
    fn an_add_here_with_no_daemon_blames_the_daemon_and_not_the_folder() {
        let words = not_added_alert(&ProjectNotAdded::HostAway(None), "/srv/api", None);

        assert_eq!(
            words,
            something_went_wrong(ClientError::Disconnected.to_string())
        );
    }

    #[test]
    fn an_add_whose_connection_dropped_says_so_unless_the_host_said_why() {
        let AlertWords { title, message } =
            not_added_alert(&ProjectNotAdded::HostAway(None), "/srv/api", Some("box"));
        assert_eq!(title, t!("error-host-unreachable-title", host = "box"));
        assert_eq!(
            message,
            t!("error-host-dropped", path = "/srv/api", host = "box")
        );

        let said = "ssh: Connection refused".to_owned();
        let refusal = ProjectNotAdded::HostAway(Some(said.clone()));
        let words = not_added_alert(&refusal, "/srv/api", Some("box"));
        assert_eq!(words.message, said);
    }
}
