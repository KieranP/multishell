//! What a batch of the watcher's changes asks for: looks, scans, reads, and word of the files.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use multishell_core::shared::path_id::canonical_path_text;

use super::change_routing::{ChangeTargets, reported_paths};
use super::order::GitStateEvent;
use super::project_look::LookScope;
use super::{AskTiming, GitWatch, Pending, Row, WatcherBatch};

impl GitWatch {
    pub(super) fn take_batch(&mut self, batch: WatcherBatch) {
        if let WatcherBatch::Changed(paths) = &batch {
            self.note_folders_changed_themselves(paths);
        }
        let (real_folders, git_directories) = (self.real_folders(), self.git_directories());
        let changed: Vec<PathBuf> = match batch {
            WatcherBatch::Changed(paths) => reported_paths(&paths, &real_folders, &git_directories),
            WatcherBatch::Everything => real_folders
                .iter()
                .chain(&git_directories)
                .cloned()
                .collect(),
        };
        self.counters
            .note_file_events(changed.iter().collect::<HashSet<_>>().len());
        if changed.is_empty() {
            self.look_at_every_project(LookScope::default());
            return;
        }
        let git_directories: HashMap<PathBuf, PathBuf> = self
            .projects
            .iter()
            .filter_map(|(folder, project)| {
                Some((folder.clone(), project.common_directory.clone()?))
            })
            .collect();
        let real_folders: Vec<&Path> = real_folders.iter().map(PathBuf::as_path).collect();
        let targets = ChangeTargets::new(&changed, &git_directories, &real_folders);
        let projects: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for project in &projects {
            self.ask_for_look(
                project,
                LookScope {
                    compares_records: targets
                        .projects_with_git_directory_changes
                        .contains(project),
                    ..LookScope::default()
                },
            );
        }
        for row in self.rows.values() {
            if targets.projects_with_git_changes.contains(&row.project)
                || row.real_folder().is_some_and(|folder| {
                    targets.worktrees_with_ignore_rule_changes.contains(folder)
                })
            {
                row.ignore.with(|verdicts| verdicts.forget_all());
            }
        }
        if self.order.is_frontmost {
            for project in &targets.projects_with_git_changes {
                self.ask_for_scan(project, AskTiming::OnceSettled);
            }
        }
        self.watch_replaced_folders_again(|row| {
            targets
                .projects_with_git_directory_changes
                .contains(&row.project)
        });
        self.report_files_changed(&targets);
        let wanted: Vec<PathBuf> = self.wanted_rows().collect();
        for folder in wanted {
            let Some(row) = self.rows.get(&folder) else {
                continue;
            };
            if targets.projects_with_git_changes.contains(&row.project) {
                self.ask_for_read(&folder, Pending::Everything, AskTiming::OnceSettled);
            } else if let Some(paths) = file_changes_in(&targets, row) {
                self.ask_for_read(
                    &folder,
                    Pending::Paths(paths.iter().cloned().collect()),
                    AskTiming::OnceSettled,
                );
            }
        }
    }

    /// Ahead of the front and ignore guards: a file tab is often read beside
    /// the editor changing it, and a tracked file can sit under an ignored folder.
    fn report_files_changed(&mut self, targets: &ChangeTargets) {
        for (folder, row) in &self.rows {
            let paths = if targets.projects_with_git_changes.contains(&row.project) {
                None
            } else if let Some(paths) = file_changes_in(targets, row) {
                let embedded = row
                    .real_folder()
                    .and_then(|it| targets.embedded_repositories_with_git_changes.get(it));
                Some(
                    paths
                        .iter()
                        .chain(embedded.into_iter().flatten())
                        .flat_map(|path| spellings(path))
                        .collect(),
                )
            } else {
                continue;
            };
            self.outbox.push(GitStateEvent::FilesChanged {
                worktree: folder.clone(),
                paths,
            });
        }
    }
}

/// As the watcher heard it and as git prints it, which differ on a Mac where a name is stored
/// decomposed. The app holds either: a listing of the disk spells names as the disk does.
fn spellings(path: &Path) -> impl Iterator<Item = String> {
    let heard = path.to_string_lossy().into_owned();
    let canonical = Some(canonical_path_text(&heard)).filter(|it| *it != heard);
    std::iter::once(heard).chain(canonical)
}

fn file_changes_in<'a>(targets: &'a ChangeTargets, row: &Row) -> Option<&'a Vec<PathBuf>> {
    targets.file_changes_by_worktree.get(row.real_folder()?)
}
