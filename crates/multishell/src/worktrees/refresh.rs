//! Asking git for a project's worktrees again: the list that replaces the
//! stored ones, and the mark on a project git cannot read.

use std::path::PathBuf;

use gpui::{App, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{Client, ClientError, RequestFailure};
use multishell_git::{FolderKind, ListedWorktree};

use super::list_reads::WorktreeListReads;
use super::stages;
use crate::app::log_error;
use crate::dialogs::alert_words::{AlertWords, git_not_found, something_went_wrong};
use crate::dialogs::alerts::{alert, alert_in_main_window};
use crate::dialogs::ask_failure::host_away_alert;
use crate::git_state::read_wanted_statuses;
use crate::hosts::{Hosts, host_of_project};
use crate::review_comments::{delete_review_files, read_review_files_of_new_worktrees};
use crate::words::t;
use crate::workspace_state::{change_if_changed, is_project_listed};
use crate::{agent_launch, projects};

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
        alert_in_main_window(&AlertWords::new(unreadable_title(project), said), cx);
    }
}

/// A refresh the user asked for: a failure told before is told again, and its rows'
/// badges and its branches are read too, as no file event may bring them.
pub(crate) fn refresh_project_on_request(project: ProjectId, cx: &mut App) -> Task<()> {
    let Some(host) = host_of_project(&project, cx) else {
        return Task::ready(());
    };
    let host = host.to_host_name();
    let listing = list_again_on_request(project.clone(), cx);
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        cx.update(|cx| match refreshed {
            _ if !is_project_listed(&project, cx) => {}
            Refreshed::NoGit => alert(&git_not_found(host.as_deref()), cx),
            Refreshed::HostAway => alert(&host_away_alert(host.as_deref(), cx), cx),
            Refreshed::Failed(said) => alert(&something_went_wrong(said), cx),
            refreshed => tell_if_newly_unreadable(&project, refreshed, cx),
        });
    })
}

/// At launch, as every list fails quietly where this machine has no git.
pub(crate) fn tell_if_git_is_missing(cx: &mut App) {
    let Some(client) = Hosts::client(None, cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        if is_git_missing(&client).await == Some(true) {
            cx.update(|cx| alert(&git_not_found(None), cx));
        }
    })
    .detach();
}

/// `None` where the host does not answer, which is said elsewhere.
pub(crate) async fn is_git_missing(client: &Client) -> Option<bool> {
    match client.folder_kind(PathBuf::from("/")).await {
        Err(ClientError::Refused(RequestFailure::NoGit)) => Some(true),
        Ok(_) | Err(ClientError::Refused(_)) => Some(false),
        Err(_) => None,
    }
}

/// As `refresh_project_on_request`, for a caller that tells the user itself.
pub(crate) fn list_again_on_request(project: ProjectId, cx: &mut App) -> Task<Refreshed> {
    let client = Hosts::of_project(&project, cx);
    if client.is_some() {
        projects::clear_unreadable(&project, cx);
    }
    let listing = list_again(project.clone(), cx);
    cx.spawn(async move |cx| {
        let refreshed = listing.await;
        if let (Refreshed::Listed, Some(client)) = (&refreshed, client) {
            read_wanted_statuses(&project, &client, cx).await;
            read_branches_again(project, &client).await;
        }
        refreshed
    })
}

/// Its default branch and merged badges, past the pace the watch keeps.
pub(crate) async fn read_branches_again(project: ProjectId, client: &Client) {
    if let Err(error) = client.read_branches(project.to_path_buf()).await {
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
        let error = match client.list_worktrees(project.to_path_buf()).await {
            Ok(listed) => return cx.update(|cx| take_list(&project, serial, listed, cx)),
            Err(error) => error,
        };
        match error {
            ClientError::Refused(RequestFailure::NoGit) => Refreshed::NoGit,
            ClientError::Refused(RequestFailure::Git(refusal)) => {
                match client.folder_kind(project.to_path_buf()).await {
                    Ok(FolderKind::Missing) => Refreshed::FolderGone,
                    Ok(_) => {
                        cx.update(|cx| take_unreadable(&project, serial, refusal.to_string(), cx))
                    }
                    Err(error) => failed(&error),
                }
            }
            error => failed(&error),
        }
    })
}

fn failed(error: &ClientError) -> Refreshed {
    log_error("listing a project's worktrees", error);
    match error {
        ClientError::Disconnected => Refreshed::HostAway,
        error => Refreshed::Failed(error.to_string()),
    }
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
    let mut forgotten = Vec::new();
    change_if_changed(cx, |store| {
        let dropped = store.replace_worktrees(discovered, project, &removing);
        let has_changed = dropped.is_some();
        forgotten = dropped.unwrap_or_default();
        has_changed
    });
    stages::forget(&forgotten, cx);
    agent_launch::forget_first_tabs(&forgotten, cx);
    delete_review_files(&forgotten, cx);
    read_review_files_of_new_worktrees(cx);
    Refreshed::Listed
}

fn take_unreadable(project: &ProjectId, serial: u64, said: String, cx: &mut App) -> Refreshed {
    let is_overtaken = cx
        .default_global::<WorktreeListReads>()
        .is_overtaken(project, serial);
    if !is_project_listed(project, cx) || is_overtaken {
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
    use multishell_core::model::worktree::WorktreeId;
    use std::path::{Path, PathBuf};

    use gpui::TestAppContext;

    use super::*;
    use crate::agent_launch::FirstTab;
    use crate::git_state;
    use crate::test_support::scratch_project::git;
    use crate::workspace::always_read_as_in_front;
    use crate::workspace_state::{
        change, empty_store_for_test, saved_workspace, set_store_for_test,
    };
    use crate::worktrees::stages::{Stage, StageFailure};

    const WIDGETS: &str = "/repos/widgets";

    fn context_with_widgets() -> (tempfile::TempDir, TestAppContext) {
        let (folder, mut store) = empty_store_for_test();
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

    fn linked_checkout(worktree: &WorktreeId) -> ListedWorktree {
        ListedWorktree {
            folder: worktree.to_path_buf(),
            is_primary: false,
            ..main_checkout()
        }
    }

    #[test]
    fn a_project_git_cannot_read_is_dimmed_and_is_news_once_until_git_lists_it() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        let is_news = |refreshed| matches!(refreshed, Refreshed::Unreadable { is_news: true, .. });
        cx.update(|cx| {
            assert!(is_news(refused(&widgets, cx)));
            assert!(projects::is_unavailable(&widgets, cx));
            assert!(!is_news(refused(&widgets, cx)));

            let serial = begin(cx);
            let listed = take_list(&widgets, serial, vec![main_checkout()], cx);

            assert_eq!(listed, Refreshed::Listed);
            assert!(!projects::is_unavailable(&widgets, cx));
            assert!(is_news(refused(&widgets, cx)));
        });
    }

    #[test]
    fn a_list_git_failed_keeps_the_worktrees_and_their_tabs_and_lets_an_earlier_one_land() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        let fix = WorktreeId::new("/repos/widgets-fix");
        let linked = linked_checkout(&fix);
        cx.update(|cx| {
            let first = begin(cx);
            take_list(&widgets, first, vec![main_checkout()], cx);
            change(cx, |store| {
                store.open_tab(&WorktreeId::new(WIDGETS), None, None);
            });
            let earlier = begin(cx);

            refused(&widgets, cx);
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.worktrees_of(&widgets).count(), 1);
            assert_eq!(workspace.sessions_in(&WorktreeId::new(WIDGETS)).count(), 1);

            let landed = take_list(&widgets, earlier, vec![main_checkout(), linked], cx);
            assert_eq!(landed, Refreshed::Listed);
            assert!(saved_workspace(cx).unwrap().worktree(&fix).is_some());
            assert!(!projects::is_unavailable(&widgets, cx));
        });
    }

    #[test]
    fn a_removals_row_outlives_gits_record_only_from_the_records_removal_on_while_it_runs() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        let fix = WorktreeId::new("/repos/widgets-fix");
        let linked = linked_checkout(&fix);
        let removing = Stage::RemovingWorktree {
            moves_to_trash: false,
        };
        let refused = StageFailure::PreDeleteHook {
            has_timed_out: false,
            said: String::new(),
        };
        for (stage, failure, is_kept) in [
            (Stage::PreDeleteHook, None, false),
            (removing, None, true),
            (Stage::PreDeleteHook, Some(refused), false),
            (Stage::PostDeleteHook, None, true),
            (Stage::DeletingBranch, None, true),
        ] {
            cx.update(|cx| {
                let serial = begin(cx);
                take_list(&widgets, serial, vec![main_checkout(), linked.clone()], cx);
                let claim = stages::begin(&fix, &widgets, stage, cx).unwrap();
                if let Some(failure) = failure.clone() {
                    stages::fail(&claim, failure, cx);
                }

                let serial = begin(cx);
                take_list(&widgets, serial, vec![main_checkout()], cx);

                let is_listed = saved_workspace(cx).unwrap().worktree(&fix).is_some();
                assert_eq!(is_listed, is_kept, "{stage:?} {failure:?}");
                assert_eq!(stages::has_stage(&fix, cx), is_kept, "{stage:?}");
                stages::end(&claim, cx);
            });
        }
    }

    #[test]
    fn a_worktree_made_again_where_one_went_before_its_first_tab_opened_starts_a_plain_shell() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        let fix = WorktreeId::new("/repos/widgets-fix");
        let linked = linked_checkout(&fix);
        let list = |listed: Vec<ListedWorktree>, cx: &mut App| {
            let serial = begin(cx);
            take_list(&widgets, serial, listed, cx);
        };
        let first = FirstTab::Agent {
            id: "claude".to_owned(),
            task: Some("Fix the login".to_owned()),
        };
        for is_project_removed in [false, true] {
            cx.update(|cx| {
                list(vec![main_checkout(), linked.clone()], cx);
                agent_launch::expect_first_tab(&fix, first.clone(), cx);
                if is_project_removed {
                    projects::remove_project(&widgets, cx);
                    change(cx, |store| store.add_project(Path::new(WIDGETS), None));
                } else {
                    list(vec![main_checkout()], cx);
                }
                list(vec![main_checkout(), linked.clone()], cx);

                agent_launch::open_default_tab(&fix, cx);
                let workspace = saved_workspace(cx).unwrap();
                let agents: Vec<_> = workspace.sessions_in(&fix).map(|it| &it.agent_id).collect();
                assert_eq!(agents, [&None], "project removed: {is_project_removed}");
            });
        }
    }

    #[test]
    fn a_refresh_the_user_asks_for_tells_again_of_a_project_still_unreadable() {
        let scratch = crate::test_support::scratch_project::scratch();
        let project = ProjectId::new(&scratch.repository);
        scratch.cx.update(|cx| {
            refused(&project, cx);
            assert!(matches!(
                refused(&project, cx),
                Refreshed::Unreadable { is_news: false, .. }
            ));

            refresh_project_on_request(project.clone(), cx).detach();

            assert!(matches!(
                refused(&project, cx),
                Refreshed::Unreadable { is_news: true, .. }
            ));
        });
    }

    #[test]
    fn a_refresh_the_user_asks_for_reads_the_branches_though_the_window_is_behind_another() {
        let mut scratch = crate::test_support::scratch_project::scratch();
        let project = ProjectId::new(&scratch.repository);
        let default_is = |name: &'static str, project: ProjectId| {
            move |cx: &mut TestAppContext| {
                let default = cx.update(|cx| git_state::default_branch_of(&project, cx).cloned());
                default.is_some_and(|it| it.short_name == name)
            }
        };
        scratch.cx.update(git_state::start);
        scratch.until(default_is("main", project.clone()));
        let trunk = "refs/remotes/origin/trunk";
        git(&project, &["update-ref", trunk, "HEAD"]);
        git(
            &project,
            &["symbolic-ref", "refs/remotes/origin/HEAD", trunk],
        );

        let listing = scratch
            .cx
            .update(|cx| list_again_on_request(project.clone(), cx));

        assert_eq!(scratch.finish(listing), Refreshed::Listed);
        scratch.until(default_is("origin/trunk", project));
    }

    #[test]
    fn a_refresh_the_user_asks_for_reads_the_badges_of_the_rows_in_view_though_behind_another() {
        for is_expanded in [true, false] {
            let mut scratch = crate::test_support::scratch_project::scratch();
            let project = ProjectId::new(&scratch.repository);
            let main = WorktreeId::new(&scratch.repository);
            let linked = WorktreeId::new(scratch.create("feat"));
            scratch.cx.update(|cx| {
                change(cx, |store| {
                    store.select_worktree(Some(&main));
                    store.set_expanded(&project, is_expanded);
                });
                git_state::start(cx);
            });
            let has_edit = |worktree: WorktreeId| {
                move |cx: &mut TestAppContext| {
                    cx.read(|cx| {
                        git_state::status_of(&worktree, cx).is_some_and(|it| it.untracked == 1)
                    })
                }
            };
            for folder in [&main, &linked] {
                std::fs::write(folder.join("new.txt"), "a\n").unwrap();
            }

            let listing = scratch.cx.update(|cx| list_again_on_request(project, cx));

            assert_eq!(scratch.finish(listing), Refreshed::Listed);
            scratch.until(has_edit(main));
            if is_expanded {
                scratch.until(has_edit(linked));
            } else {
                assert!(
                    scratch
                        .cx
                        .read(|cx| git_state::status_of(&linked, cx).is_none())
                );
            }
        }
    }

    #[test]
    fn a_worktree_whose_add_was_killed_is_shown_made_with_its_status_once_its_lock_is_old() {
        let mut scratch = crate::test_support::scratch_project::scratch();
        let project = ProjectId::new(&scratch.repository);
        let folder = scratch.root.join("killed");
        let added = folder.to_str().unwrap();
        git(&project, &["worktree", "add", "-q", "-b", "killed", added]);
        let lock = project.join(".git/worktrees/killed/locked");
        std::fs::write(&lock, "initializing").unwrap();
        scratch.cx.update(|cx| {
            always_read_as_in_front(cx);
            git_state::start(cx);
        });
        let listing = scratch.cx.update(|cx| refresh_project(project.clone(), cx));
        scratch.finish(listing);
        let is_being_made = |cx: &App| {
            let workspace = saved_workspace(cx).unwrap();
            workspace
                .worktree(&WorktreeId::new(&folder))
                .unwrap()
                .is_initializing
        };
        assert!(scratch.cx.read(is_being_made));

        let an_hour = std::time::Duration::from_secs(3600);
        let lock = std::fs::File::options().append(true).open(lock).unwrap();
        lock.set_modified(std::time::SystemTime::now() - an_hour)
            .unwrap();
        scratch
            .cx
            .executor()
            .advance_clock(std::time::Duration::from_secs(60));

        scratch.until(|cx| {
            cx.read(|cx| {
                !is_being_made(cx) && git_state::status_of(&WorktreeId::new(&folder), cx).is_some()
            })
        });
    }

    #[test]
    fn a_refusal_marks_no_project_removed_meanwhile_nor_one_a_later_list_found() {
        let (_folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        cx.update(|cx| {
            let earlier = begin(cx);
            let later = begin(cx);
            take_list(&widgets, later, vec![main_checkout()], cx);
            let overtaken = take_unreadable(&widgets, earlier, "fatal".to_owned(), cx);
            assert_eq!(overtaken, Refreshed::Overtaken);

            projects::remove_project(&widgets, cx);
            assert_eq!(refused(&widgets, cx), Refreshed::Overtaken);
            assert!(!projects::is_unavailable(&widgets, cx));
        });
    }

    #[test]
    fn a_list_saying_what_the_last_did_saves_nothing() {
        let (folder, cx) = context_with_widgets();
        let widgets = ProjectId::new(WIDGETS);
        let file = folder.path().join("state.json");
        let land = || {
            cx.update(|cx| {
                let serial = begin(cx);
                take_list(&widgets, serial, vec![main_checkout()], cx);
            });
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        };
        land();
        assert!(file.exists());
        std::fs::remove_file(&file).unwrap();
        land();
        assert!(
            !file.exists(),
            "an unchanged list wrote the state file again"
        );
    }
}
