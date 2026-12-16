//! Asking git for a project's worktrees again: the list that replaces the
//! stored ones, and the mark on a project git cannot read.

use std::path::PathBuf;

use gpui::{App, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{Client, ClientError, FolderKind, ListedWorktree, RequestFailure};

use super::list_reads::WorktreeListReads;
use super::stages;
use crate::alert_words::git_not_found;
use crate::app::log_error;
use crate::hosts::{Hosts, host_of_project};
use crate::projects;
use crate::review_comments::{delete_review_files, read_review_files_of_new_worktrees};
use crate::words::t;
use crate::workspace::{alert, alert_in_main_window};
use crate::workspace_state::{change, saved_workspace};

/// What asking for a project's worktrees came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refreshed {
    Listed,
    /// A later list landed first, or the project was removed meanwhile.
    Overtaken,
    HostAway,
    NoGit,
    /// The folder is not there, which the daemon's watch reports.
    FolderGone,
    /// git's words; `is_news` where the project was not marked already.
    Unreadable {
        said: String,
        is_news: bool,
    },
    Failed(String),
}

/// Replaces the project's worktrees with git's list, and tells the user once
/// of a project git cannot read: each event and minute asks again.
pub(crate) fn refresh_project(project: ProjectId, cx: &mut App) -> Task<()> {
    let listing = list_again(project.clone(), cx);
    tell_news(project, listing, cx)
}

fn tell_news(project: ProjectId, listing: Task<Refreshed>, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        cx.update(|cx| tell_if_newly_unreadable(&project, refreshed, cx));
    })
}

fn tell_if_newly_unreadable(project: &ProjectId, refreshed: Refreshed, cx: &mut App) {
    if let Refreshed::Unreadable {
        said,
        is_news: true,
    } = refreshed
    {
        alert_in_main_window(&unreadable_title(project), &said, cx);
    }
}

/// A refresh the user asked for: a failure told before is told again, and
/// its branches are read too.
pub(crate) fn refresh_project_on_request(project: ProjectId, cx: &mut App) -> Task<()> {
    let host = host_of_project(&project, cx);
    let listing = list_again_on_request(project.clone(), cx);
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        cx.update(|cx| {
            if refreshed == Refreshed::NoGit {
                alert(&git_not_found(host.as_deref()), cx);
            }
            tell_if_newly_unreadable(&project, refreshed, cx);
        });
    })
}

/// At launch, as every list fails quietly where this machine has no git.
pub(crate) fn tell_if_git_is_missing(cx: &mut App) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        let asked = client.folder_kind(PathBuf::from("/")).await;
        if let Err(ClientError::Refused(RequestFailure::NoGit)) = asked {
            cx.update(|cx| alert(&git_not_found(None), cx));
        }
    })
    .detach();
}

/// As `refresh_project_on_request`, for a caller that tells the user itself.
pub(crate) fn list_again_on_request(project: ProjectId, cx: &mut App) -> Task<Refreshed> {
    projects::clear_unreadable(&project, cx);
    let client = Hosts::of_project(&project, cx);
    let listing = list_again(project.clone(), cx);
    cx.spawn(async move |_| {
        let refreshed = listing.await;
        if let (Refreshed::Listed, Some(client)) = (&refreshed, client) {
            read_branches_again(project, &client).await;
        }
        refreshed
    })
}

/// Its default branch and merged badges, past the pace the watch keeps.
pub(crate) async fn read_branches_again(project: ProjectId, client: &Client) {
    if let Err(error) = client.read_branches(project).await {
        log_error("reading a project's branches", &error);
    }
}

pub(crate) fn unreadable_title(project: &ProjectId) -> String {
    t!(
        "error-project-unreadable-title",
        project = Project::new(project).name()
    )
}

/// Bar a list a later one beat, keeping rows whose removal outlives their record.
fn list_again(project: ProjectId, cx: &mut App) -> Task<Refreshed> {
    let Some(client) = Hosts::of_project(&project, cx) else {
        return Task::ready(Refreshed::HostAway);
    };
    let serial = cx.default_global::<WorktreeListReads>().begin();
    cx.spawn(async move |cx| {
        let error = match client.list_worktrees(project.clone()).await {
            Ok(listed) => return cx.update(|cx| take_list(&project, serial, listed, cx)),
            Err(error) => error,
        };
        match error {
            ClientError::Refused(RequestFailure::NoGit) => Refreshed::NoGit,
            ClientError::Refused(RequestFailure::Git(said)) => {
                match client.folder_kind(project.clone()).await {
                    Ok(FolderKind::Missing) => Refreshed::FolderGone,
                    Ok(_) => cx.update(|cx| take_unreadable(&project, serial, said, cx)),
                    Err(error) => failed(&error),
                }
            }
            error => failed(&error),
        }
    })
}

fn failed(error: &ClientError) -> Refreshed {
    log_error("listing a project's worktrees", error);
    Refreshed::Failed(error.to_string())
}

fn take_list(
    project: &ProjectId,
    serial: u64,
    listed: Vec<ListedWorktree>,
    cx: &mut App,
) -> Refreshed {
    if !cx
        .default_global::<WorktreeListReads>()
        .lands(project, serial)
    {
        return Refreshed::Overtaken;
    }
    projects::clear_unreadable(project, cx);
    let removing = stages::removals_outliving_their_record(cx);
    let discovered = listed
        .into_iter()
        .map(|listed| stored_worktree(listed, project))
        .collect();
    let forgotten = change(cx, |store| {
        store.replace_worktrees(discovered, project, &removing)
    })
    .unwrap_or_default();
    stages::forget(&forgotten, cx);
    delete_review_files(&forgotten, cx);
    read_review_files_of_new_worktrees(cx);
    Refreshed::Listed
}

fn take_unreadable(project: &ProjectId, serial: u64, said: String, cx: &mut App) -> Refreshed {
    let is_listed =
        saved_workspace(cx).is_some_and(|workspace| workspace.project(project).is_some());
    let is_overtaken = cx
        .default_global::<WorktreeListReads>()
        .is_overtaken(project, serial);
    if !is_listed || is_overtaken {
        return Refreshed::Overtaken;
    }
    let is_news = projects::mark_unreadable(project, cx);
    Refreshed::Unreadable { said, is_news }
}

fn stored_worktree(listed: ListedWorktree, project: &ProjectId) -> Worktree {
    let mut worktree = Worktree::new(&listed.folder, project.clone(), listed.head);
    worktree.branch = listed.branch;
    worktree.is_primary = listed.is_primary;
    worktree.is_locked = listed.is_locked;
    worktree.is_initializing = listed.is_initializing;
    worktree.is_bare = listed.is_bare;
    worktree.created_at = listed.created_at;
    worktree
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::TestAppContext;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;
    use crate::git_state;
    use crate::workspace_state::set_store_for_test;
    use crate::worktrees::stages::{Stage, StageFailure};

    const WIDGETS: &str = "/repos/widgets";

    fn context_with_widgets() -> (tempfile::TempDir, TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(Path::new(WIDGETS), None);
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        (folder, cx)
    }

    fn begin(cx: &mut App) -> u64 {
        cx.default_global::<WorktreeListReads>().begin()
    }

    fn refused(project: &ProjectId, cx: &mut App) -> Refreshed {
        let serial = begin(cx);
        take_unreadable(
            project,
            serial,
            "fatal: not a git repository".to_owned(),
            cx,
        )
    }

    fn main_checkout() -> ListedWorktree {
        ListedWorktree {
            folder: PathBuf::from(WIDGETS),
            head: "abc".to_owned(),
            branch: Some("main".to_owned()),
            is_primary: true,
            is_locked: false,
            is_initializing: false,
            is_bare: false,
            created_at: None,
        }
    }

    #[test]
    fn a_project_git_cannot_read_is_dimmed_and_is_news_once_until_git_lists_it() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::from(WIDGETS);
        let is_news = |refreshed| matches!(refreshed, Refreshed::Unreadable { is_news: true, .. });
        cx.update(|cx| {
            assert!(is_news(refused(&widgets, cx)));
            assert!(projects::is_missing(&widgets, cx));
            assert!(!is_news(refused(&widgets, cx)));

            let serial = begin(cx);
            let listed = take_list(&widgets, serial, vec![main_checkout()], cx);

            assert_eq!(listed, Refreshed::Listed);
            assert!(!projects::is_missing(&widgets, cx));
            assert!(is_news(refused(&widgets, cx)));
        });
    }

    #[test]
    fn a_removals_row_outlives_gits_record_only_from_the_records_removal_on_while_it_runs() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::from(WIDGETS);
        let fix = PathBuf::from("/repos/widgets-fix");
        let linked = ListedWorktree {
            folder: fix.clone(),
            is_primary: false,
            ..main_checkout()
        };
        let removing = Stage::RemovingWorktree {
            moves_to_trash: false,
        };
        let refused = StageFailure::NotRemoved(crate::alert_words::no_agent_chosen());
        for (stage, failure, is_kept) in [
            (Stage::PreDeleteHook, None, false),
            (removing, None, true),
            (removing, Some(refused), false),
            (Stage::PostDeleteHook, None, true),
            (Stage::DeletingBranch, None, true),
        ] {
            cx.update(|cx| {
                let serial = begin(cx);
                take_list(&widgets, serial, vec![main_checkout(), linked.clone()], cx);
                assert!(stages::begin(&fix, &widgets, "fix", stage, cx));
                if let Some(failure) = failure.clone() {
                    stages::fail(&fix, failure, cx);
                }

                let serial = begin(cx);
                take_list(&widgets, serial, vec![main_checkout()], cx);

                let is_listed = saved_workspace(cx).unwrap().worktree(&fix).is_some();
                assert_eq!(is_listed, is_kept, "{stage:?} {failure:?}");
                assert_eq!(stages::stage_of(&fix, cx).is_some(), is_kept, "{stage:?}");
                stages::end(&fix, cx);
            });
        }
    }

    #[test]
    fn a_refresh_the_user_asks_for_tells_again_of_a_project_still_unreadable() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::from(WIDGETS);
        cx.update(|cx| {
            refused(&widgets, cx);

            refresh_project_on_request(widgets.clone(), cx).detach();

            assert!(matches!(
                refused(&widgets, cx),
                Refreshed::Unreadable { is_news: true, .. }
            ));
        });
    }

    #[test]
    fn a_refresh_the_user_asks_for_reads_the_branches_though_the_window_is_behind_another() {
        let mut scratch = crate::scratch_project::scratch();
        let project = scratch.repository.clone();
        let found = |cx: &mut TestAppContext| {
            cx.update(|cx| git_state::default_branch_of(&project, cx).is_some())
        };
        scratch.cx.update(|cx| git_state::start(false, cx));
        let listing = scratch.cx.update(|cx| refresh_project(project.clone(), cx));
        scratch.finish(listing);
        assert!(!found(&mut scratch.cx));

        let listing = scratch
            .cx
            .update(|cx| list_again_on_request(project.clone(), cx));

        assert_eq!(scratch.finish(listing), Refreshed::Listed);
        scratch.until(found);
    }

    #[test]
    fn a_refusal_marks_no_project_removed_meanwhile_nor_one_a_later_list_found() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::from(WIDGETS);
        cx.update(|cx| {
            let earlier = begin(cx);
            let later = begin(cx);
            take_list(&widgets, later, vec![main_checkout()], cx);
            let overtaken = take_unreadable(&widgets, earlier, "fatal".to_owned(), cx);
            assert_eq!(overtaken, Refreshed::Overtaken);

            projects::remove_project(&widgets, cx);
            assert_eq!(refused(&widgets, cx), Refreshed::Overtaken);
            assert!(!projects::is_missing(&widgets, cx));
        });
    }
}
