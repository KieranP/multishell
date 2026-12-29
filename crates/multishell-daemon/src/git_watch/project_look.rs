//! Looks at a project's folder and git directory, each on a task of its own, so a dead mount holds
//! up its own project alone. See docs/design/worktrees/watching-and-status-reads.md.

use std::path::{Path, PathBuf};

use multishell_git::{WorktreeRecords, common_git_directory};

use super::shared_settings::{MovedSharedSettings, SharedSettingsStamp, read_if_moved};
use super::watcher_arming::{NewlyWatched, presence_watch};
use super::{AskTiming, Finished, GitStateEvent, GitWatch, Pending};
use crate::blocking_work::on_blocking_thread;

/// What a look takes in beside whether the folder is there and its shared settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LookScope {
    /// Whether git's records of the worktrees moved.
    pub(super) compares_records: bool,
    /// Whether the git directory went, or came where there was none.
    pub(super) checks_git_directory: bool,
    /// The git directory afresh, as a first look and one at a project back from missing do.
    pub(super) finds_git_directory: bool,
}

impl LookScope {
    fn joined_with(self, other: LookScope) -> LookScope {
        LookScope {
            compares_records: self.compares_records || other.compares_records,
            checks_git_directory: self.checks_git_directory || other.checks_git_directory,
            finds_git_directory: self.finds_git_directory || other.finds_git_directory,
        }
    }
}

/// What the watch knows of a project as a look begins.
struct LookOrder {
    git: Option<PathBuf>,
    project: PathBuf,
    was_missing: bool,
    common_directory: Option<PathBuf>,
    shared_settings_stamp: Option<SharedSettingsStamp>,
    scope: LookScope,
}

pub(super) struct ProjectLook {
    is_missing: bool,
    /// `None` where they are as last read, or the project is missing.
    shared_settings: Option<MovedSharedSettings>,
    git_directory: GitDirectoryLook,
}

enum GitDirectoryLook {
    NotLookedAt,
    Records(WorktreeRecords),
    Gone,
    Found(FoundGitDirectory),
}

#[derive(Default)]
pub(super) struct FoundGitDirectory {
    pub(super) real_folder: Option<PathBuf>,
    /// `None` where the folder is no repository, or there is no git to ask.
    pub(super) common_directory: Option<PathBuf>,
    pub(super) records: WorktreeRecords,
}

impl GitWatch {
    /// What is asked for during a look waits for the next, which begins once this one lands.
    pub(super) fn ask_for_look(&mut self, project: &Path, scope: LookScope) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if watch.is_being_looked_at {
            watch.next_look = Some(watch.next_look.unwrap_or_default().joined_with(scope));
            return;
        }
        watch.is_being_looked_at = true;
        let order = LookOrder {
            git: self.git.clone(),
            project: project.to_path_buf(),
            was_missing: watch.is_missing,
            common_directory: watch.common_directory.clone(),
            shared_settings_stamp: watch.shared_settings_stamp.clone(),
            scope: LookScope {
                finds_git_directory: scope.finds_git_directory || !watch.has_been_looked_at,
                ..scope
            },
        };
        let (project, finished) = (project.to_path_buf(), self.finished.clone());
        tokio::spawn(async move {
            let look = look_at(order).await;
            let _watch_ended = finished.send(Finished::Look { project, look });
        });
    }

    pub(super) fn look_at_every_project(&mut self, scope: LookScope) {
        let projects: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for project in projects {
            self.ask_for_look(&project, scope);
        }
    }

    pub(super) fn finish_look(&mut self, project: &Path, look: Option<ProjectLook>) {
        if let Some(look) = look {
            self.take_look(project, look);
        }
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        watch.is_being_looked_at = false;
        let next_look = watch.next_look.take();
        // Before the next look, or a burst's looks in a row would hold them for its length.
        self.start_due_work();
        if let Some(scope) = next_look {
            self.ask_for_look(project, scope);
        }
    }

    fn take_look(&mut self, project: &Path, look: ProjectLook) {
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        let is_first = !std::mem::replace(&mut watch.has_been_looked_at, true);
        let was_missing = std::mem::replace(&mut watch.is_missing, look.is_missing);
        if is_first || was_missing != look.is_missing {
            self.outbox.push(GitStateEvent::ProjectPresence {
                project: project.to_path_buf(),
                is_missing: look.is_missing,
            });
        }
        if let Some(moved) = look.shared_settings {
            watch.shared_settings_stamp = moved.stamp;
            self.outbox.push(GitStateEvent::SharedSettings {
                project: moved.project,
                reading: moved.reading,
            });
        }
        let is_list_moved = match look.git_directory {
            GitDirectoryLook::NotLookedAt => false,
            GitDirectoryLook::Records(records) => {
                let is_moved = watch.records != records;
                watch.records = records;
                is_moved
            }
            GitDirectoryLook::Gone => {
                watch.common_directory = None;
                watch.records = WorktreeRecords::default();
                true
            }
            GitDirectoryLook::Found(found) if is_first => {
                watch.keep(found);
                self.arm_watcher(NewlyWatched {
                    projects: vec![project.to_path_buf()],
                    ..NewlyWatched::default()
                });
                false
            }
            GitDirectoryLook::Found(found) => {
                self.watch_again(project, found, was_missing);
                true
            }
        };
        if is_list_moved {
            self.outbox.push(GitStateEvent::WorktreesChanged {
                project: project.to_path_buf(),
            });
        }
    }

    /// Reads all of a project whose git directory was found again. One back from missing is a new
    /// folder, so what was armed over the old one is let go.
    fn watch_again(&mut self, project: &Path, found: FoundGitDirectory, is_new_folder: bool) {
        let rows: Vec<PathBuf> = self
            .rows
            .iter()
            .filter(|(_, row)| row.project == project)
            .map(|(folder, _)| folder.clone())
            .collect();
        let Some(watch) = self.projects.get_mut(project) else {
            return;
        };
        if is_new_folder && let Some(watcher) = &self.watcher {
            let mut stale: Vec<PathBuf> = rows
                .iter()
                .filter_map(|folder| Some(self.rows.get(folder)?.real_folder()?.to_path_buf()))
                .collect();
            stale.extend(watch.common_directory.clone());
            stale.extend(presence_watch(project, watch));
            watcher.let_go(stale);
        }
        watch.keep(found);
        watch.is_watched = false;
        for folder in rows {
            if let Some(row) = self.rows.get_mut(&folder) {
                row.resolved = None;
                row.is_watched = false;
                let is_wanted = row.order.is_status_wanted();
                self.resolve(folder.clone());
                if is_wanted {
                    self.ask_for_read(&folder, Pending::Everything, AskTiming::AtOnce);
                }
            }
        }
        self.arm_watcher(NewlyWatched {
            projects: vec![project.to_path_buf()],
            ..NewlyWatched::default()
        });
        self.ask_for_scan(project, AskTiming::AtOnce);
    }
}

/// `None` where the look itself failed, which says nothing of the project.
async fn look_at(order: LookOrder) -> Option<ProjectLook> {
    let LookOrder {
        git,
        project,
        was_missing,
        common_directory,
        shared_settings_stamp,
        scope,
    } = order;
    let (folder, known_common_directory) = (project.clone(), common_directory.clone());
    let (is_missing, shared_settings, is_common_directory_gone) = on_blocking_thread(move || {
        let is_missing = !folder.is_dir();
        let shared_settings = match is_missing {
            true => None,
            false => read_if_moved(
                folder,
                shared_settings_stamp.as_ref(),
                dirs::home_dir().as_deref(),
            ),
        };
        let is_common_directory_gone = scope.checks_git_directory
            && known_common_directory.is_some_and(|common_directory| !common_directory.is_dir());
        (is_missing, shared_settings, is_common_directory_gone)
    })
    .await
    .ok()?;
    let git_directory = if scope.finds_git_directory || (was_missing && !is_missing) {
        GitDirectoryLook::Found(find_git_directory(git.as_deref(), project).await)
    } else {
        let common_directory = common_directory.filter(|_| !is_common_directory_gone);
        match common_directory {
            None if scope.checks_git_directory && !is_missing => {
                let found = find_git_directory(git.as_deref(), project).await;
                match found.common_directory {
                    Some(_) => GitDirectoryLook::Found(found),
                    None if is_common_directory_gone => GitDirectoryLook::Gone,
                    None => GitDirectoryLook::NotLookedAt,
                }
            }
            None if is_common_directory_gone => GitDirectoryLook::Gone,
            Some(common_directory) if scope.compares_records => {
                GitDirectoryLook::Records(read_records(Some(common_directory)).await)
            }
            _ => GitDirectoryLook::NotLookedAt,
        }
    };
    Some(ProjectLook {
        is_missing,
        shared_settings,
        git_directory,
    })
}

async fn find_git_directory(git: Option<&Path>, project: PathBuf) -> FoundGitDirectory {
    let real_folder = on_blocking_thread(move || std::fs::canonicalize(project).ok())
        .await
        .ok()
        .flatten();
    let common_directory = match (git, &real_folder) {
        (Some(git), Some(folder)) => common_git_directory(git, folder).await.ok(),
        _ => None,
    };
    FoundGitDirectory {
        records: read_records(common_directory.clone()).await,
        real_folder,
        common_directory,
    }
}

/// What git's records say now; none for a project with no git directory.
async fn read_records(common_directory: Option<PathBuf>) -> WorktreeRecords {
    let Some(common_directory) = common_directory else {
        return WorktreeRecords::default();
    };
    on_blocking_thread(move || WorktreeRecords::read(&common_directory))
        .await
        .unwrap_or_default()
}
