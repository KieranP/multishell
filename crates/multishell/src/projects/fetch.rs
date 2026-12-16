//! A project's Fetch, from its menu or the helper: its default remote
//! fetched, then what that moved read again.

use std::collections::BTreeSet;

use gpui::{App, Global, Task};
use multishell_core::model::project::ProjectId;
use multishell_daemon::{ClientError, RequestFailure};

use crate::app::log_error;
use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::saved_workspace;
use crate::worktrees;

#[derive(Default)]
struct FetchingProjects(BTreeSet<ProjectId>);

impl Global for FetchingProjects {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FetchFailure {
    NoGit,
    Failed { title: String, message: String },
}

impl From<ClientError> for FetchFailure {
    fn from(error: ClientError) -> FetchFailure {
        match error {
            ClientError::Refused(RequestFailure::NoGit) => FetchFailure::NoGit,
            ClientError::Refused(RequestFailure::FetchTimedOut) => FetchFailure::Failed {
                title: t!("error-fetch-timed-out-title"),
                message: t!("error-fetch-timed-out-message"),
            },
            error => FetchFailure::Failed {
                title: t!("error-fetch-failed-title"),
                message: error.to_string(),
            },
        }
    }
}

/// Until what the fetch moved is read again too.
pub(crate) fn is_fetching(project: &ProjectId, cx: &App) -> bool {
    cx.try_global::<FetchingProjects>()
        .is_some_and(|fetching| fetching.0.contains(project))
}

/// Answered once the worktrees and merges are read again, and at once where
/// the project is being fetched already or went meanwhile.
pub(crate) fn fetch(project: ProjectId, cx: &mut App) -> Task<Result<(), FetchFailure>> {
    let fetching = &mut cx.default_global::<FetchingProjects>().0;
    if !fetching.insert(project.clone()) {
        return Task::ready(Ok(()));
    }
    cx.refresh_windows();
    let client = Hosts::of_project(&project, cx);
    cx.spawn(async move |cx| {
        let fetched = match client {
            Some(client) => {
                let fetched = client.fetch(project.clone()).await;
                let listing = cx.update(|cx| worktrees::refresh_project(project.clone(), cx));
                listing.await;
                if let Err(error) = client.read_branches(project.clone()).await {
                    log_error("reading a fetched project's branches", &error);
                }
                fetched
            }
            None => Err(ClientError::Disconnected),
        };
        cx.update(|cx| {
            cx.global_mut::<FetchingProjects>().0.remove(&project);
            cx.refresh_windows();
            let is_listed =
                saved_workspace(cx).is_some_and(|workspace| workspace.project(&project).is_some());
            if is_listed {
                fetched.map_err(FetchFailure::from)
            } else {
                Ok(())
            }
        })
    })
}

/// The menu's Fetch, whose failure is an alert.
pub(crate) fn fetch_from_menu(project: ProjectId, cx: &mut App) {
    let fetching = fetch(project, cx);
    cx.spawn(async move |cx| {
        let (title, message) = match fetching.await {
            Ok(()) => return,
            Err(FetchFailure::Failed { title, message }) => (title, message),
            Err(FetchFailure::NoGit) => (
                t!("error-fetch-failed-title"),
                RequestFailure::NoGit.to_string(),
            ),
        };
        cx.update(|cx| alert_in_main_window(&title, &message, cx));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use crate::git_state;
    use crate::scratch_project::{Scratch, git, scratch};
    use crate::workspace_state::change;

    use super::*;

    fn with_remote(scratch: &Scratch) {
        let upstream = scratch.root.join("upstream");
        std::fs::create_dir(&upstream).unwrap();
        git(&upstream, &["init", "-q", "-b", "main"]);
        git(&upstream, &["commit", "-q", "--allow-empty", "-m", "first"]);
        let from = upstream.to_str().unwrap();
        git(&scratch.repository, &["remote", "add", "origin", from]);
    }

    #[test]
    fn a_fetch_spins_until_the_branches_are_read_again_and_a_second_one_waits_for_nothing() {
        let mut scratch = scratch();
        with_remote(&scratch);
        let project = scratch.repository.clone();
        let (first, second) = scratch.cx.update(|cx| {
            git_state::start(false, cx);
            assert!(git_state::default_branch_of(&project, cx).is_none());
            (fetch(project.clone(), cx), fetch(project.clone(), cx))
        });

        assert_eq!(scratch.finish(second), Ok(()));
        assert!(scratch.cx.update(|cx| is_fetching(&project, cx)));
        assert_eq!(scratch.finish(first), Ok(()));

        assert!(!scratch.cx.update(|cx| is_fetching(&project, cx)));
        scratch.until(|cx| cx.update(|cx| git_state::default_branch_of(&project, cx).is_some()));
        git(
            &scratch.repository,
            &["rev-parse", "--verify", "-q", "origin/main"],
        );
    }

    #[test]
    fn a_refused_fetch_fails_in_gits_words_and_one_of_a_removed_project_says_nothing() {
        let mut scratch = scratch();
        git(
            &scratch.repository,
            &["remote", "add", "origin", "/no/such/repository"],
        );
        let project = scratch.repository.clone();

        let fetching = scratch.cx.update(|cx| fetch(project.clone(), cx));
        let failure = scratch.finish(fetching).unwrap_err();
        let fetching = scratch.cx.update(|cx| {
            let fetching = fetch(project.clone(), cx);
            change(cx, |store| store.remove_project(&project));
            fetching
        });
        let of_removed = scratch.finish(fetching);

        assert!(
            matches!(&failure, FetchFailure::Failed { message, .. }
                if message.contains("/no/such/repository")),
            "{failure:?}"
        );
        assert_eq!(of_removed, Ok(()));
    }

    #[test]
    fn a_fetch_that_never_answered_is_told_apart_from_one_git_refused() {
        let timed_out = FetchFailure::from(ClientError::Refused(RequestFailure::FetchTimedOut));
        let refused = FetchFailure::from(ClientError::Refused(RequestFailure::Git(
            "fatal: no such remote".to_owned(),
        )));

        assert_eq!(
            timed_out,
            FetchFailure::Failed {
                title: "Fetch did not finish".to_owned(),
                message: "The remote did not answer in time, or it asked for a password. \
                          Multishell has no terminal to type one into: use an SSH key or a git \
                          credential helper."
                    .to_owned(),
            }
        );
        assert_eq!(
            refused,
            FetchFailure::Failed {
                title: "Fetch failed".to_owned(),
                message: "fatal: no such remote".to_owned(),
            }
        );
    }
}
