//! The app's order taken over from the one before: what is watched no more, and what is read for
//! being new, shown or in front.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use multishell_git::FileMarks;

use super::ignore_verdicts::SharedIgnoreVerdicts;
use super::project_look::LookScope;
use super::watcher_arming::NewlyWatched;
use super::{GitWatch, GitWatchOrder, Pending, ProjectWatch, Row};

impl GitWatch {
    pub(super) fn apply_order(&mut self, order: GitWatchOrder) {
        let counting_changed = order.counting != self.order.counting;
        let came_to_front = order.is_frontmost && !self.order.is_frontmost;
        let mut new_projects = Vec::new();
        let mut rescanned = HashSet::new();
        let mut newly_wanted = Vec::new();
        let mut unresolved = Vec::new();
        let kept: HashSet<&Path> = order
            .projects
            .iter()
            .map(|it| it.folder.as_path())
            .collect();
        self.projects
            .retain(|folder, _| kept.contains(folder.as_path()));
        let worktrees: HashSet<&Path> = order
            .projects
            .iter()
            .flat_map(|project| project.worktrees.iter().map(|it| it.folder.as_path()))
            .collect();
        let gone: Vec<PathBuf> = self
            .rows
            .keys()
            .filter(|folder| !worktrees.contains(folder.as_path()))
            .cloned()
            .collect();
        for folder in gone {
            self.rows.remove(&folder);
            self.log.forget(&folder);
            self.memo.forget(&folder);
        }
        for project in &order.projects {
            if !self.projects.contains_key(&project.folder) {
                self.projects
                    .insert(project.folder.clone(), ProjectWatch::default());
                new_projects.push(project.folder.clone());
            }
            let Some(watch) = self.projects.get_mut(&project.folder) else {
                continue;
            };
            let is_moved = match order.is_frontmost {
                true => watch.order != *project,
                false => watch.order.default_branch_override != project.default_branch_override,
            };
            if is_moved {
                rescanned.insert(project.folder.clone());
            }
            watch.order = project.clone();
            for worktree in &project.worktrees {
                let is_newly_wanted = match self.rows.get_mut(&worktree.folder) {
                    Some(row) => {
                        let was_wanted = row.order.is_status_wanted();
                        if row.order.branch != worktree.branch {
                            row.reported_branch_mismatch = None;
                        }
                        row.order = worktree.clone();
                        // Read again, as its counts are from its project's default branch.
                        let changes_project = !order.lists(&row.project, &worktree.folder);
                        if changes_project {
                            row.project.clone_from(&project.folder);
                        }
                        let is_newly_wanted = worktree.is_status_wanted() && !was_wanted;
                        if is_newly_wanted {
                            // The app drops what it hears of a tree being written.
                            row.reported = None;
                        }
                        is_newly_wanted || (changes_project && worktree.is_status_wanted())
                    }
                    None => {
                        unresolved.push(worktree.folder.clone());
                        self.rows.insert(
                            worktree.folder.clone(),
                            Row {
                                project: project.folder.clone(),
                                order: worktree.clone(),
                                resolved: None,
                                is_watched: false,
                                due: None,
                                pending: Pending::Nothing,
                                reported: None,
                                own_marks: FileMarks::default(),
                                reported_branch_mismatch: None,
                                ignore: SharedIgnoreVerdicts::default(),
                            },
                        );
                        worktree.is_status_wanted()
                    }
                };
                if is_newly_wanted {
                    newly_wanted.push(worktree.folder.clone());
                }
            }
        }
        for project in &new_projects {
            self.ask_for_look(project, LookScope::default());
        }
        for worktree in unresolved {
            self.resolve(worktree);
        }
        if counting_changed {
            self.log.invalidate();
        }
        if came_to_front {
            // The global excludes file may have changed while behind, raising no event.
            self.forget_ignore_answers();
        }
        let was_read_behind = self.order.read_behind.clone();
        self.order = order;
        self.arm_watcher(NewlyWatched::default());
        if counting_changed || came_to_front {
            self.read_everything();
            if came_to_front {
                // Another machine adding a worktree on a share raises no event here.
                self.look_at_every_project(LookScope {
                    compares_records: true,
                    ..LookScope::default()
                });
            }
        } else {
            let read_behind = self.order.read_behind.clone();
            if !self.order.is_frontmost
                && read_behind != was_read_behind
                && let Some(folder) = read_behind
                && self
                    .rows
                    .get(&folder)
                    .is_some_and(|row| row.order.is_status_wanted())
            {
                newly_wanted.push(folder);
            }
            // A new or newly shown row's files were written before the watcher
            // saw them, so no event brings them.
            for folder in newly_wanted {
                self.ask_for_read(&folder, Pending::Everything, false);
            }
        }
        // Behind another app no round scans them.
        for project in rescanned.into_iter().chain(new_projects) {
            self.ask_for_scan(&project, false);
        }
    }
}
