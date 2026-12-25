//! Which folders the watcher is over, and the reads and scans held until it is.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::project_look::LookScope;
use super::{Finished, GitWatch, Pending, ProjectWatch, ResolvedFolder, volume};

/// Rows wait this long for the watcher before they are read without it: a mount that stops
/// answering as it is armed holds up the rest.
const ARMING_PATIENCE: Duration = Duration::from_secs(5);

/// What the watcher was armed over and had not been.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NewlyWatched {
    pub(super) worktrees: Vec<PathBuf>,
    pub(super) projects: Vec<PathBuf>,
}

impl GitWatch {
    /// Every worktree folder and git directory, and each project's parent, whose events say the
    /// project went or came back. One whose volume has not answered yet would hold up the arming.
    pub(super) fn arm_watcher(&self, newly_watched: NewlyWatched) {
        let mut recursive: Vec<PathBuf> = self
            .rows
            .values()
            .filter_map(|row| Some(row.real_folder()?.to_path_buf()))
            .collect();
        recursive.extend(
            self.projects
                .values()
                .filter_map(|project| project.common.clone()),
        );
        let parents: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, project)| project.has_been_looked_at)
            .filter_map(|(folder, project)| project_parent(folder, project))
            .collect();
        let arming = self
            .watcher
            .as_ref()
            .map(|watcher| watcher.watch_only(&recursive, &parents));
        if newly_watched == NewlyWatched::default() {
            return;
        }
        let finished = self.finished.clone();
        tokio::spawn(async move {
            if let Some(mut arming) = arming.map(Box::pin)
                && tokio::time::timeout(ARMING_PATIENCE, &mut arming)
                    .await
                    .is_err()
            {
                let _watch_ended = finished.send(Finished::Armed(newly_watched.clone()));
                arming.await;
            }
            let _watch_ended = finished.send(Finished::Armed(newly_watched));
        });
    }

    /// One armed late was read meanwhile, and is read again for what changed in between.
    pub(super) fn finish_arming(&mut self, newly_watched: &NewlyWatched) {
        for worktree in &newly_watched.worktrees {
            let was_watched = self
                .rows
                .get_mut(worktree)
                .is_some_and(|row| std::mem::replace(&mut row.is_watched, true));
            if was_watched {
                self.ask_for_read(worktree, Pending::Everything, false);
            }
        }
        for project in &newly_watched.projects {
            let was_watched = self
                .projects
                .get_mut(project)
                .is_some_and(|watch| std::mem::replace(&mut watch.is_watched, true));
            if was_watched {
                self.ask_for_scan(project, false);
            }
            // A worktree added after the records were read and before the watcher was over them.
            self.ask_for_look(
                project,
                LookScope {
                    compares_records: true,
                    ..LookScope::default()
                },
            );
        }
    }

    pub(super) fn resolve(&self, worktree: PathBuf) {
        let (resolve_folder, finished) = (self.resolve_folder, self.finished.clone());
        tokio::task::spawn_blocking(move || {
            let resolved = resolve_folder(&worktree);
            let _watch_ended = finished.send(Finished::Resolved { worktree, resolved });
        });
    }
}

/// The folder watched for the project going or coming back. A missing one has no real folder, and
/// its parent as named still reports it.
pub(super) fn project_parent(folder: &Path, project: &ProjectWatch) -> Option<PathBuf> {
    let folder = project.real_folder.as_deref().unwrap_or(folder);
    Some(folder.parent()?.to_path_buf())
}

/// Asks the disk.
pub(super) fn resolve_folder(folder: &Path) -> ResolvedFolder {
    let real_folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    ResolvedFolder {
        is_on_shared_volume: volume::is_on_shared_volume(&real_folder),
        real_folder,
    }
}
