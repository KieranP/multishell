//! A project's Fetch, from its menu or the helper: its default remote
//! fetched, then what that moved read again.

use std::collections::BTreeSet;

use gpui::{App, Global, Task};
use multishell_core::model::project::{Host, ProjectId};
use multishell_daemon::{ClientError, RequestFailure};

use crate::dialogs::alert_words::{
    AlertWords, connection_dropped, failure_or_status, git_not_found,
};
use crate::dialogs::alerts::alert_in_main_window;
use crate::dialogs::ask_failure::client_or_away_alert;
use crate::hosts::host_of_project;
use crate::words::t;
use crate::workspace_state::is_project_listed;
use crate::worktrees;

#[derive(Default)]
struct FetchingProjects(BTreeSet<ProjectId>);

impl Global for FetchingProjects {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FetchFailure {
    NoGit,
    Failed(AlertWords),
}

fn fetch_failure(error: ClientError, host: Option<&str>) -> FetchFailure {
    FetchFailure::Failed(match (error, host) {
        (ClientError::Refused(RequestFailure::NoGit), _) => return FetchFailure::NoGit,
        (ClientError::Refused(RequestFailure::RemoteTimedOut), _) => fetch_timed_out(),
        (ClientError::Disconnected, Some(host)) => {
            connection_dropped(host, t!("error-fetch-cut-off"))
        }
        (error, _) => AlertWords::new(t!("error-fetch-failed-title"), failure_or_status(&error)),
    })
}

pub(crate) fn fetch_timed_out() -> AlertWords {
    AlertWords::new(
        t!("error-fetch-timed-out-title"),
        t!("error-fetch-timed-out-message"),
    )
}

/// Until what the fetch moved is read again too.
pub(crate) fn is_fetching(project: &ProjectId, cx: &App) -> bool {
    cx.try_global::<FetchingProjects>()
        .is_some_and(|fetching| fetching.0.contains(project))
}

/// Answered once the worktrees and merges are read again, and at once where
/// the project is being fetched already or went meanwhile.
pub(crate) fn fetch(project: ProjectId, cx: &mut App) -> Task<Result<(), FetchFailure>> {
    let Some(host) = host_of_project(&project, cx) else {
        return Task::ready(Ok(()));
    };
    let host = host.to_host_name();
    let fetching = &mut cx.default_global::<FetchingProjects>().0;
    if !fetching.insert(project.clone()) {
        return Task::ready(Ok(()));
    }
    cx.refresh_windows();
    let client = client_or_away_alert(host.as_deref(), cx);
    cx.spawn(async move |cx| {
        let fetched = match client {
            Ok(client) => {
                let fetched = client.fetch(project.to_path_buf()).await;
                let listing = cx.update(|cx| worktrees::refresh_project(project.clone(), cx));
                listing.await;
                worktrees::read_branches_again(project.clone(), &client).await;
                fetched.map_err(|error| fetch_failure(error, host.as_deref()))
            }
            Err(words) => Err(FetchFailure::Failed(words)),
        };
        cx.update(|cx| {
            cx.global_mut::<FetchingProjects>().0.remove(&project);
            cx.refresh_windows();
            if is_project_listed(&project, cx) {
                fetched
            } else {
                Ok(())
            }
        })
    })
}

/// The menu's Fetch, whose failure is an alert.
pub(crate) fn fetch_from_menu(project: ProjectId, cx: &mut App) {
    let host = host_of_project(&project, cx).and_then(Host::to_host_name);
    let fetching = fetch(project, cx);
    cx.spawn(async move |cx| {
        if let Err(failure) = fetching.await {
            let words = alert_of(failure, host.as_deref());
            cx.update(|cx| alert_in_main_window(&words, cx));
        }
    })
    .detach();
}

fn alert_of(failure: FetchFailure, host: Option<&str>) -> AlertWords {
    match failure {
        FetchFailure::Failed(words) => words,
        FetchFailure::NoGit => git_not_found(host),
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::GitRefusal;
    use multishell_subprocess::program_exit::ProgramExit;
    use multishell_test_support::scratch::write_script;

    use crate::git_state;
    use crate::test_support::scratch_project::{
        DROPPED, Scratch, cut_once_begun, git, host_not_connected, let_go, scratch,
        scratch_on_a_host, waiting_script,
    };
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
        let project = ProjectId::new(&scratch.repository);
        let (first, second) = scratch.cx.update(|cx| {
            git_state::start(cx);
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
        let project = ProjectId::new(&scratch.repository);

        let fetching = scratch.cx.update(|cx| fetch(project.clone(), cx));
        let failure = scratch.finish(fetching).unwrap_err();
        let fetching = scratch.cx.update(|cx| {
            let fetching = fetch(project.clone(), cx);
            change(cx, |store| store.remove_project(&project));
            fetching
        });
        let of_removed = scratch.finish(fetching);

        assert!(
            matches!(&failure, FetchFailure::Failed(words)
                if words.message.contains("/no/such/repository")),
            "{failure:?}"
        );
        assert_eq!(of_removed, Ok(()));
    }

    #[test]
    fn a_project_removed_from_a_host_is_not_fetched_in_a_folder_of_this_machine_at_its_path() {
        let (mut scratch, _daemon) = scratch_on_a_host();
        with_remote(&scratch);
        let project = ProjectId::new(&scratch.repository);

        let fetching = scratch.cx.update(|cx| {
            change(cx, |store| store.remove_project(&project));
            fetch(project.clone(), cx)
        });

        assert_eq!(scratch.finish(fetching), Ok(()));
        let fetched = scratch.repository.join(".git/refs/remotes/origin/main");
        assert!(!fetched.exists());
    }

    #[test]
    fn a_fetch_on_an_away_host_says_so_and_one_cut_off_says_the_host_may_finish_it() {
        let (mut scratch, daemon) = scratch_on_a_host();
        with_remote(&scratch);
        let hook = scratch.repository.join(".git/hooks/reference-transaction");
        write_script(&waiting_script(&scratch), &hook).unwrap();
        let project = ProjectId::new(&scratch.repository);

        let fetching = scratch.cx.update(|cx| fetch(project.clone(), cx));
        cut_once_begun(&mut scratch, &daemon);
        let cut_off = scratch.finish(fetching);
        let_go(&scratch);
        let fetching = scratch.cx.update(|cx| fetch(project.clone(), cx));
        let away = scratch.finish(fetching);

        let message = "The host may still finish the fetch.".to_owned();
        let dropped = AlertWords::new(DROPPED.to_owned(), message);
        assert_eq!(cut_off, Err(FetchFailure::Failed(dropped)));
        assert_eq!(away, Err(FetchFailure::Failed(host_not_connected())));
    }

    #[test]
    fn a_fetch_where_git_is_missing_alerts_as_any_other_step_does_naming_its_host() {
        for host in [None, Some("build-box")] {
            let failure = fetch_failure(ClientError::Refused(RequestFailure::NoGit), host);
            assert_eq!(alert_of(failure, host), git_not_found(host));
        }
    }

    #[test]
    fn a_fetch_that_never_answered_is_told_apart_from_one_git_refused() {
        let failed = |failure| fetch_failure(ClientError::Refused(failure), None);
        let timed_out = failed(RequestFailure::RemoteTimedOut);
        let refused = |said: &str| {
            failed(RequestFailure::Git(GitRefusal::Ended {
                arguments: vec!["fetch".to_owned()],
                said: said.to_owned(),
                exit: ProgramExit::Code(128),
            }))
        };

        assert_eq!(
            timed_out,
            FetchFailure::Failed(AlertWords {
                title: "Fetch did not finish".to_owned(),
                message: "The remote did not answer in time, or it asked for a password. \
                          Multishell has no terminal to type one into: use an SSH key or a git \
                          credential helper."
                    .to_owned(),
            })
        );
        for (said, message) in [
            ("fatal: no such remote", "fatal: no such remote"),
            ("", "Exit status 128."),
        ] {
            let title = "Fetch failed".to_owned();
            let message = message.to_owned();
            let failed = FetchFailure::Failed(AlertWords { title, message });
            assert_eq!(refused(said), failed);
        }
    }
}
