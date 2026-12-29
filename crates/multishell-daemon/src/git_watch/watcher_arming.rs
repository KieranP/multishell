//! Which folders the watcher is over, and the reads and scans held until it is.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::project_look::LookScope;
use super::{AskTiming, Finished, GitWatch, Pending, ProjectWatch, ResolvedFolder, Row, volume};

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
    /// Every worktree folder and git directory, and the folder whose events say each project went
    /// or came back. One whose volume has not answered yet would hold up the arming.
    pub(super) fn arm_watcher(&self, newly_watched: NewlyWatched) {
        let mut recursive = self.real_folders();
        recursive.extend(self.git_directories());
        let presences: Vec<PathBuf> = self
            .projects
            .iter()
            .filter(|(_, project)| project.has_been_looked_at)
            .filter_map(|(folder, project)| presence_watch(folder, project))
            .collect();
        let arming = self
            .watcher
            .as_ref()
            .map(|watcher| watcher.watch_only(&recursive, &presences));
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
                self.ask_for_read(worktree, Pending::Everything, AskTiming::AtOnce);
            }
        }
        for project in &newly_watched.projects {
            let was_watched = self
                .projects
                .get_mut(project)
                .is_some_and(|watch| std::mem::replace(&mut watch.is_watched, true));
            if was_watched {
                self.ask_for_scan(project, AskTiming::AtOnce);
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

    pub(super) fn note_folders_changed_themselves(&mut self, changed: &[PathBuf]) {
        let changed: HashSet<&Path> = changed.iter().map(PathBuf::as_path).collect();
        for row in self.rows.values_mut() {
            row.needs_watching_again |= row.real_folder().is_some_and(|it| changed.contains(it));
        }
    }

    /// Of the worktrees `is_asked_for` answers for. One still missing is tried again next time.
    pub(super) fn watch_replaced_folders_again(&mut self, is_asked_for: impl Fn(&Row) -> bool) {
        let (mut replaced, mut stale) = (Vec::new(), Vec::new());
        for (folder, row) in &mut self.rows {
            if row.needs_watching_again && is_asked_for(row) {
                row.needs_watching_again = false;
                row.is_watched = false;
                replaced.push(folder.clone());
                stale.extend(row.real_folder().map(Path::to_path_buf));
            }
        }
        if replaced.is_empty() {
            return;
        }
        if let Some(watcher) = &self.watcher {
            watcher.let_go(stale);
        }
        for folder in replaced {
            let row = self.rows.get(&folder);
            if row.is_some_and(|row| row.order.is_status_wanted()) {
                self.ask_for_read(&folder, Pending::Everything, AskTiming::AtOnce);
            }
            self.resolve(folder);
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

/// The folder watched for the project going or coming back: its own on macOS, where a stream over
/// its parent takes in all below it. inotify has no watch on a folder not there, so its parent.
pub(super) fn presence_watch(folder: &Path, project: &ProjectWatch) -> Option<PathBuf> {
    let folder = project.real_folder.as_deref().unwrap_or(folder);
    let watched = match cfg!(target_os = "macos") {
        true => folder,
        false => folder.parent()?,
    };
    Some(watched.to_path_buf())
}

/// Asks the disk.
pub(super) fn resolve_folder(folder: &Path) -> ResolvedFolder {
    let found = std::fs::canonicalize(folder);
    let is_missing = found.is_err();
    let real_folder = found.unwrap_or_else(|_| folder.to_path_buf());
    ResolvedFolder {
        is_missing,
        is_on_shared_volume: volume::is_on_shared_volume(&real_folder),
        real_folder,
    }
}
