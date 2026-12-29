//! The app's order taken over from the one before: what is watched no more, and what is read for
//! being new, shown or in front.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use multishell_git::FileMarks;

use super::ignore_verdicts::SharedIgnoreVerdicts;
use super::project_look::LookScope;
use super::watcher_arming::NewlyWatched;
use super::{
    AskTiming, GitWatch, GitWatchOrder, Pending, ProjectWatch, Row, WatchedProject, WatchedWorktree,
};

/// What an order asks to be read that the one before did not.
#[derive(Default)]
struct FirstReads {
    new_projects: Vec<PathBuf>,
    rescanned_projects: HashSet<PathBuf>,
    unresolved_rows: Vec<PathBuf>,
    newly_wanted_rows: Vec<PathBuf>,
}

impl GitWatch {
    pub(super) fn apply_order(&mut self, order: GitWatchOrder) {
        let counting_changed = order.counting != self.order.counting;
        let came_to_front = order.is_frontmost && !self.order.is_frontmost;
        self.drop_unlisted(&order);
        let mut first = FirstReads::default();
        for project in &order.projects {
            self.take_project(project, &order, &mut first);
        }
        for project in &first.new_projects {
            self.ask_for_look(project, LookScope::default());
        }
        for worktree in first.unresolved_rows {
            self.resolve(worktree);
        }
        if counting_changed {
            self.status_log.invalidate();
            for row in self.rows.values_mut() {
                row.owes_recount = row.reported.is_some() && row.order.is_status_wanted();
            }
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
        } else {
            // A new or newly shown row's files were written before the watcher
            // saw them, so no event brings them.
            let read_behind = self.newly_read_behind(was_read_behind.as_deref());
            for folder in first.newly_wanted_rows.into_iter().chain(read_behind) {
                self.ask_for_read(&folder, Pending::Everything, AskTiming::AtOnce);
            }
        }
        if came_to_front {
            // Another machine adding a worktree on a share raises no event here.
            self.look_at_every_project(LookScope {
                compares_records: true,
                ..LookScope::default()
            });
        }
        // Behind another app no round or event scans them.
        for project in first
            .rescanned_projects
            .into_iter()
            .chain(first.new_projects)
        {
            self.ask_for_scan(&project, AskTiming::AtOnce);
        }
    }

    fn drop_unlisted(&mut self, order: &GitWatchOrder) {
        let projects: HashSet<&Path> = order
            .projects
            .iter()
            .map(|it| it.folder.as_path())
            .collect();
        self.projects
            .retain(|folder, _| projects.contains(folder.as_path()));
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
            self.status_log.forget(&folder);
            self.untracked_lines.forget(&folder);
        }
    }

    fn take_project(
        &mut self,
        project: &WatchedProject,
        order: &GitWatchOrder,
        first: &mut FirstReads,
    ) {
        let watch = self
            .projects
            .entry(project.folder.clone())
            .or_insert_with(|| {
                first.new_projects.push(project.folder.clone());
                ProjectWatch::default()
            });
        let is_moved = match order.is_frontmost {
            true => !watch.order.is_scanned_alike(project),
            false => {
                watch.order.default_branch_override != project.default_branch_override
                    || project.has_a_worktree_made_since(&watch.order)
            }
        };
        if is_moved {
            first.rescanned_projects.insert(project.folder.clone());
        }
        watch.order = project.clone();
        for worktree in &project.worktrees {
            let is_newly_wanted = match self.rows.get_mut(&worktree.folder) {
                Some(row) => {
                    // Read again, as its counts are from its project's default branch.
                    let changes_project = !order.lists(&row.project, &worktree.folder);
                    if changes_project {
                        row.project.clone_from(&project.folder);
                    }
                    let is_newly_wanted = row.take_order(worktree);
                    is_newly_wanted || (changes_project && worktree.is_status_wanted())
                }
                None => {
                    first.unresolved_rows.push(worktree.folder.clone());
                    let row = Row::unread(&project.folder, worktree);
                    self.rows.insert(worktree.folder.clone(), row);
                    worktree.is_status_wanted()
                }
            };
            if is_newly_wanted {
                first.newly_wanted_rows.push(worktree.folder.clone());
            }
        }
    }

    /// The row an app behind another now asks to have read, where it did not before.
    fn newly_read_behind(&self, was_read_behind: Option<&Path>) -> Option<PathBuf> {
        let folder = self.order.read_behind.as_ref()?;
        let is_new = !self.order.is_frontmost && Some(folder.as_path()) != was_read_behind;
        let is_wanted = self.rows.get(folder)?.order.is_status_wanted();
        (is_new && is_wanted).then(|| folder.clone())
    }
}

impl Row {
    fn unread(project: &Path, order: &WatchedWorktree) -> Row {
        Row {
            project: project.to_path_buf(),
            order: order.clone(),
            resolved: None,
            is_watched: false,
            needs_watching_again: false,
            due: None,
            pending: Pending::Nothing,
            reported: None,
            owes_recount: false,
            own_marks: FileMarks::default(),
            reported_branch_mismatch: None,
            ignore: SharedIgnoreVerdicts::default(),
        }
    }

    /// Whether its status is wanted now and was not before.
    fn take_order(&mut self, order: &WatchedWorktree) -> bool {
        let is_newly_wanted = order.is_status_wanted() && !self.order.is_status_wanted();
        if self.order.branch != order.branch {
            self.reported_branch_mismatch = None;
        }
        self.order = order.clone();
        if is_newly_wanted {
            // The app drops what it hears of a tree being written.
            self.reported = None;
        }
        is_newly_wanted
    }
}
