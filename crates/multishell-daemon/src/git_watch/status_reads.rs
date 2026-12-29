//! When each worktree's status is read, and what a read that lands tells the app. See
//! docs/design/worktrees/watching-and-status-reads.md.

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_git::{DefaultBranch, WorktreeStatus, read_status};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::status_read_log::ReadTicket;
use super::{AskTiming, Finished, GitStateEvent, GitWatch, Pending, Row};

impl GitWatch {
    pub(super) fn wanted_rows(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.rows
            .iter()
            .filter(|(_, row)| row.order.is_status_wanted())
            .map(|(folder, _)| folder.clone())
    }

    /// Behind another app, only the worktree whose files are on screen and one whose badge
    /// counts by a setting since changed. The rest are asked for whole at the front.
    pub(super) fn may_read(&self, folder: &Path) -> bool {
        let is_shown = self.order.is_frontmost || self.order.read_behind.as_deref() == Some(folder);
        self.rows
            .get(folder)
            .is_some_and(|row| (is_shown || row.owes_recount) && self.is_readable(row))
    }

    fn is_readable(&self, row: &Row) -> bool {
        let project = self.projects.get(&row.project);
        !row.order.is_being_written && !project.is_some_and(|it| it.is_missing)
    }

    /// A burst is never pushed back by the next change, nor a read sooner than the pace.
    pub(super) fn ask_for_read(&mut self, folder: &Path, pending: Pending, timing: AskTiming) {
        if !self.may_read(folder) {
            return;
        }
        let Some(row) = self.rows.get_mut(folder) else {
            return;
        };
        row.pending.add(pending);
        // Read again once the read under way lands: the change may postdate it.
        if self.status_log.is_reading(folder) {
            return;
        }
        let earliest = (self.clock)() + timing.delay();
        let paced = self
            .status_log
            .next_due(folder)
            .map_or(earliest, |due| earliest.max(due));
        row.due = Some(row.due.map_or(paced, |due| due.min(paced)));
    }

    pub(super) fn start_read(
        &mut self,
        folder: &Path,
        pending: Pending,
        reply: Option<oneshot::Sender<Option<WorktreeStatus>>>,
    ) {
        let (Some(git), Some(row)) = (self.git.clone(), self.rows.get(folder)) else {
            if let Some(reply) = reply {
                let _asker_gone = reply.send(None);
            }
            return;
        };
        let base = self.default_branch_of(&row.project).cloned();
        let real_folder = row.real_folder().unwrap_or(folder).to_path_buf();
        let ignore = row.ignore.clone();
        let (counting, untracked_lines, finished) = (
            self.order.counting,
            self.untracked_lines.clone(),
            self.finished.clone(),
        );
        if let Some(row) = self.rows.get_mut(folder) {
            row.owes_recount = false;
        }
        let ticket = self.status_log.begin(folder);
        let worktree = folder.to_path_buf();
        let slots = self.status_read_slots.clone();
        tokio::spawn(async move {
            // Timed from the slot, or a wait for one would pace the row out.
            let _slot = slots.acquire_owned().await;
            let is_ignored = match pending {
                Pending::Paths(paths) => {
                    let paths: Vec<PathBuf> = paths.into_iter().collect();
                    !ignore
                        .has_changes_git_does_not_ignore(&git, &real_folder, &paths)
                        .await
                }
                Pending::Nothing | Pending::Everything => false,
            };
            let read = if is_ignored {
                None
            } else {
                let started = Instant::now();
                let status =
                    read_status(&git, &worktree, counting, base.as_ref(), &untracked_lines).await;
                status.ok().map(|status| (status, started.elapsed()))
            };
            let _watch_ended = finished.send(Finished::Status {
                worktree,
                ticket,
                read,
                reply,
            });
        });
    }

    pub(super) fn force_read(
        &mut self,
        worktree: &Path,
        reply: oneshot::Sender<Option<WorktreeStatus>>,
    ) {
        match self.rows.get(worktree) {
            Some(row) if self.is_readable(row) => {
                self.start_read(worktree, Pending::Everything, Some(reply));
            }
            _ => {
                let _asker_gone = reply.send(None);
            }
        }
    }

    pub(super) fn finish_read(
        &mut self,
        worktree: &Path,
        ticket: &ReadTicket,
        read: Option<(WorktreeStatus, Duration)>,
        reply: Option<oneshot::Sender<Option<WorktreeStatus>>>,
    ) {
        let counts = self.status_log.finish(ticket, read.is_some());
        let row = self.rows.get(worktree);
        let base = row
            .and_then(|row| self.default_branch_of(&row.project))
            .cloned();
        let own_marks = read.as_ref().map(|(status, _)| status.marks);
        let read = read.map(|(mut status, cost)| {
            status.marks = status.marks.counted_from(base.as_ref());
            (status, cost)
        });
        if let Some(reply) = reply {
            let _asker_gone = reply.send(read.as_ref().map(|(status, _)| status.clone()));
        }
        let Some(row) = self.rows.get_mut(worktree) else {
            return;
        };
        // A tree half written says nothing of the one it will be.
        let counts = counts && !row.order.is_being_written;
        if let (true, Some((status, cost))) = (counts, read) {
            self.status_log.remember(worktree, cost, (self.clock)());
            if status.branch == row.order.branch {
                row.reported_branch_mismatch = None;
            } else if row.reported_branch_mismatch.as_ref() != Some(&status.branch) {
                row.reported_branch_mismatch = Some(status.branch.clone());
                self.outbox.push(GitStateEvent::WorktreesChanged {
                    project: row.project.clone(),
                });
            }
            row.own_marks = own_marks.unwrap_or_default();
            if row.reported.as_ref() != Some(&status) {
                row.reported = Some(status.clone());
                self.outbox.push(GitStateEvent::Status {
                    worktree: worktree.to_path_buf(),
                    status,
                });
            }
        }
        if row.pending != Pending::Nothing && row.due.is_none() {
            let pending = std::mem::take(&mut row.pending);
            self.ask_for_read(worktree, pending, AskTiming::OnceSettled);
        }
    }

    /// A row read as the base moved may have been read before this scan, and a list of a
    /// branch's changes is read again only for a mark that moved.
    pub(super) fn tell_marks_from_base(&mut self, project: &Path) {
        let base = self.default_branch_of(project).cloned();
        for (folder, row) in &mut self.rows {
            if row.project != project || !row.order.is_status_wanted() {
                continue;
            }
            let marks = row.own_marks.counted_from(base.as_ref());
            if let Some(reported) = row.reported.as_mut().filter(|it| it.marks != marks) {
                reported.marks = marks;
                self.outbox.push(GitStateEvent::Status {
                    worktree: folder.clone(),
                    status: reported.clone(),
                });
            }
        }
    }

    /// What a branch never pushed counts as ahead is measured from the default one.
    pub(super) fn read_rows_counted_past(
        &mut self,
        bases: &[Option<DefaultBranch>],
        project: &Path,
    ) {
        let is_counted_past_one = |status: &WorktreeStatus| {
            let mut bases = bases.iter().flatten();
            bases.any(|base| status.counts_ahead_past(base))
        };
        let rows: Vec<PathBuf> = self
            .wanted_rows()
            .filter(|folder| {
                self.rows.get(folder).is_some_and(|row| {
                    row.project == project && row.reported.as_ref().is_none_or(is_counted_past_one)
                })
            })
            .collect();
        for folder in rows {
            self.ask_for_read(&folder, Pending::Everything, AskTiming::AtOnce);
        }
    }

    pub(super) fn forget_ignore_answers(&self) {
        for row in self.rows.values() {
            row.ignore.with(|verdicts| verdicts.forget_all());
        }
    }
}
