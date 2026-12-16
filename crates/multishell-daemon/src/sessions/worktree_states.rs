//! The dot a report naming only a directory leaves on the deepest watched
//! worktree holding it, told to each connection that sent a git watch order.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use multishell_core::shared::file_url::normalized;
use tokio::sync::mpsc;

use super::agent_states::AgentState;
use super::session_state::{detail, news_of, reported_pid};
use super::state_wakes::{self, StateWakes};
use crate::connection::ConnectionId;
use crate::control::{ReportedState, SessionStateReport};
use crate::process;
use crate::protocol::{Event, Frame, SessionState, StateDetail};
use crate::work_recording::timing_state_report;

pub(super) enum WorktreeMessage {
    Report {
        report: Box<SessionStateReport>,
        directory: PathBuf,
    },
    /// Replaces what the connection watches.
    Watch {
        connection: ConnectionId,
        frames: mpsc::Sender<Frame>,
        worktrees: Vec<WatchedFolder>,
    },
    /// The worktree the connection shows in a window being looked at.
    Seen {
        connection: ConnectionId,
        worktree: Option<PathBuf>,
    },
    /// The user's own clear of the worktree's dot.
    Clear(PathBuf),
    Forget(ConnectionId),
}

/// A worktree as the order names it, and with its links resolved once,
/// where it resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WatchedFolder {
    folder: PathBuf,
    resolved: Option<PathBuf>,
}

impl WatchedFolder {
    pub(super) fn resolving(folder: PathBuf) -> WatchedFolder {
        WatchedFolder {
            resolved: std::fs::canonicalize(&folder).ok(),
            folder,
        }
    }

    fn roots(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.folder.as_path()).chain(self.resolved.as_deref())
    }
}

/// A report's directory as written, `..` taken by spelling, and resolved: an
/// agent may give either.
fn spellings(directory: &Path) -> Vec<PathBuf> {
    std::iter::once(normalized(directory))
        .chain(std::fs::canonicalize(directory).ok())
        .collect()
}

/// The worktree holding the directory by the deepest root, the matching
/// root's depth, not the written path's: a link can spell a shallow one long.
fn deepest_worktree<'a>(
    spellings: &[PathBuf],
    worktrees: impl Iterator<Item = &'a WatchedFolder>,
) -> Option<&'a Path> {
    worktrees
        .filter_map(|worktree| {
            let depth = worktree
                .roots()
                .filter(|root| spellings.iter().any(|spelling| spelling.starts_with(root)))
                .map(|root| root.components().count())
                .max()?;
            Some((worktree.folder.as_path(), depth))
        })
        .max_by_key(|(_, depth)| *depth)
        .map(|(folder, _)| folder)
}

struct Watcher {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
    worktrees: Vec<WatchedFolder>,
}

#[derive(Default)]
pub(super) struct WorktreeStates {
    entries: Vec<(PathBuf, AgentState)>,
    watchers: Vec<Watcher>,
    /// Kept apart from the watchers, as a connection may say it before its
    /// first watch order lands.
    seen: HashMap<ConnectionId, PathBuf>,
    /// Reports that came while no connection watched, as before the app's
    /// first order, marked once one does.
    unplaced: Vec<(Box<SessionStateReport>, Vec<PathBuf>)>,
    wakes: StateWakes,
}

/// The most reports kept for a watch that has not come; the oldest go first.
const UNPLACED_REPORTS_KEPT: usize = 64;

/// What a worktree's dot showed, to tell a change.
type Shown = (Option<SessionState>, StateDetail);

impl WorktreeStates {
    pub(super) async fn run(mut self, mut messages: mpsc::UnboundedReceiver<WorktreeMessage>) {
        loop {
            tokio::select! {
                message = messages.recv() => match message {
                    Some(message) => self.take(message).await,
                    None => return,
                },
                () = state_wakes::sleep_until(self.wakes.next()) => self.wake().await,
            }
        }
    }

    async fn take(&mut self, message: WorktreeMessage) {
        match message {
            WorktreeMessage::Report { report, directory } => {
                // Resolved off this thread, which every session runs on.
                let spellings = tokio::task::spawn_blocking(move || spellings(&directory))
                    .await
                    .unwrap_or_default();
                if self.watchers.is_empty() {
                    if self.unplaced.len() == UNPLACED_REPORTS_KEPT {
                        self.unplaced.remove(0);
                    }
                    self.unplaced.push((report, spellings));
                } else {
                    timing_state_report(self.take_report(&report, &spellings)).await;
                }
            }
            WorktreeMessage::Watch {
                connection,
                frames,
                worktrees,
            } => self.watch(connection, frames, worktrees).await,
            WorktreeMessage::Seen {
                connection,
                worktree,
            } => self.see(connection, worktree).await,
            WorktreeMessage::Clear(worktree) => self.clear(&worktree).await,
            WorktreeMessage::Forget(connection) => {
                self.seen.remove(&connection);
                self.watchers
                    .retain(|watcher| watcher.connection != connection);
                self.forget_unwatched();
            }
        }
    }

    /// A new watcher hears what already stands on its worktrees, and that
    /// those it no longer watches stand clear.
    async fn watch(
        &mut self,
        connection: ConnectionId,
        frames: mpsc::Sender<Frame>,
        worktrees: Vec<WatchedFolder>,
    ) {
        let dropped: Vec<PathBuf> = self
            .watchers
            .iter()
            .filter(|watcher| watcher.connection == connection)
            .flat_map(|watcher| &watcher.worktrees)
            .filter(|watched| !worktrees.iter().any(|it| it.folder == watched.folder))
            .map(|watched| watched.folder.clone())
            .collect();
        for worktree in dropped {
            let _gone = frames
                .send(changed(&worktree, None, StateDetail::default()))
                .await;
        }
        self.watchers
            .retain(|watcher| watcher.connection != connection);
        self.forget_unwatched_besides(&worktrees);
        let now = Instant::now();
        for (worktree, states) in &self.entries {
            if worktrees.iter().any(|watched| watched.folder == *worktree) {
                let (state, detail) = shown(states, now);
                let _gone = frames.send(changed(worktree, state, detail)).await;
            }
        }
        self.watchers.push(Watcher {
            connection,
            frames,
            worktrees,
        });
        for (report, spellings) in std::mem::take(&mut self.unplaced) {
            self.take_report(&report, &spellings).await;
        }
    }

    /// A worktree looked at loses its Done, as a pane with the keyboard does.
    async fn see(&mut self, connection: ConnectionId, worktree: Option<PathBuf>) {
        let Some(worktree) = worktree else {
            self.seen.remove(&connection);
            return;
        };
        self.seen.insert(connection, worktree.clone());
        let Some(index) = self.entries.iter().position(|(it, _)| *it == worktree) else {
            return;
        };
        let now = Instant::now();
        let before = shown(&self.entries[index].1, now);
        self.entries[index].1.mutate(now, AgentState::mark_seen);
        self.publish(index, before, Vec::new(), now).await;
    }

    async fn clear(&mut self, worktree: &Path) {
        let Some(index) = self.entries.iter().position(|(it, _)| it == worktree) else {
            return;
        };
        let now = Instant::now();
        let before = shown(&self.entries[index].1, now);
        self.entries[index].1.mutate(now, AgentState::clear_key);
        self.publish(index, before, Vec::new(), now).await;
        self.plan(now);
    }

    /// Keys stay a subset of the worktrees someone watches.
    fn forget_unwatched(&mut self) {
        self.forget_unwatched_besides(&[]);
    }

    fn forget_unwatched_besides(&mut self, also: &[WatchedFolder]) {
        let watched: Vec<&Path> = self
            .watchers
            .iter()
            .flat_map(|watcher| &watcher.worktrees)
            .chain(also)
            .map(|watched| watched.folder.as_path())
            .collect();
        self.entries
            .retain(|(worktree, _)| watched.contains(&worktree.as_path()));
    }

    async fn take_report(&mut self, report: &SessionStateReport, spellings: &[PathBuf]) {
        let watched = self.watchers.iter().flat_map(|watcher| &watcher.worktrees);
        let Some(worktree) = deepest_worktree(spellings, watched).map(Path::to_owned) else {
            return;
        };
        let now = Instant::now();
        let pid = reported_pid(report);
        if report.state == ReportedState::Done
            && report.resumes_after_workers == Some(true)
            && report.workers_out.is_none()
        {
            self.sweep_gone_pids(now).await;
        }
        let index = match self.entries.iter().position(|(it, _)| *it == worktree) {
            Some(index) => index,
            None => {
                self.entries.push((worktree, AgentState::of_worktree()));
                self.entries.len() - 1
            }
        };
        let is_seen = self
            .seen
            .values()
            .any(|seen| *seen == self.entries[index].0);
        let before = shown(&self.entries[index].1, now);
        let note = self.entries[index]
            .1
            .mutate(now, |states| states.apply_report(report, pid, is_seen));
        let news = note.and_then(|note| news_of(note, report.is_silent == Some(true)));
        self.publish(index, before, news.into_iter().collect(), now)
            .await;
        self.plan(now);
    }

    async fn wake(&mut self) {
        let now = Instant::now();
        let due = self.wakes.take_due(now);
        if due.polls {
            self.sweep_gone_pids(now).await;
        }
        if due.sweeps
            && let Some(cutoff) = now.checked_sub(super::agent_states::FAILED_WORKER_LINGERING)
        {
            for index in 0..self.entries.len() {
                let before = shown(&self.entries[index].1, now);
                self.entries[index]
                    .1
                    .mutate(now, |states| states.remove_failed_workers(cutoff));
                self.publish(index, before, Vec::new(), now).await;
            }
        }
        self.plan(now);
    }

    async fn sweep_gone_pids(&mut self, now: Instant) {
        for index in 0..self.entries.len() {
            let states = &mut self.entries[index].1;
            let gone: Vec<i32> = states
                .tracked_pids()
                .into_iter()
                .filter(|pid| !process::is_taken(*pid))
                .collect();
            if gone.is_empty() {
                continue;
            }
            let before = shown(states, now);
            let news = states
                .note_processes_gone(&gone, false, now)
                .into_iter()
                .filter_map(|note| news_of(note, false))
                .collect();
            self.publish(index, before, news, now).await;
        }
    }

    fn plan(&mut self, now: Instant) {
        let states = self.entries.iter().map(|(_, states)| states);
        let is_tracking = states
            .clone()
            .any(|states| !states.tracked_pids().is_empty());
        let failed_sweep = states
            .filter_map(|states| {
                states.next_failed_worker_sweep(super::agent_states::FAILED_WORKER_LINGERING)
            })
            .min();
        self.wakes.plan(is_tracking, failed_sweep, now);
    }

    /// The change to every watcher of the worktree, then its news.
    async fn publish(
        &mut self,
        index: usize,
        before: Shown,
        news: Vec<crate::protocol::StateNews>,
        now: Instant,
    ) {
        let (worktree, states) = &self.entries[index];
        let (state, detail) = shown(states, now);
        let mut frames = Vec::new();
        if (state, &detail) != (before.0, &before.1) {
            frames.push(changed(worktree, state, detail));
        }
        frames.extend(news.into_iter().map(|news| {
            Frame::Event(Event::WorktreeNews {
                worktree: worktree.clone(),
                news,
            })
        }));
        for watcher in &self.watchers {
            if !watcher.worktrees.iter().any(|it| it.folder == *worktree) {
                continue;
            }
            for frame in &frames {
                let _gone = watcher.frames.send(frame.clone()).await;
            }
        }
    }
}

fn shown(states: &AgentState, now: Instant) -> Shown {
    (states.shown_state(), detail(states, now))
}

fn changed(worktree: &Path, state: Option<SessionState>, detail: StateDetail) -> Frame {
    Frame::Event(Event::WorktreeChanged {
        worktree: worktree.to_owned(),
        state,
        detail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watched(folder: &str) -> WatchedFolder {
        WatchedFolder {
            folder: PathBuf::from(folder),
            resolved: None,
        }
    }

    #[test]
    fn a_directory_marks_the_deepest_worktree_holding_it() {
        let worktrees = [
            watched("/w/repo"),
            watched("/w/repo/nested"),
            watched("/w/other"),
        ];
        let found = |path: &str| {
            deepest_worktree(&[PathBuf::from(path)], worktrees.iter()).map(Path::to_owned)
        };
        assert_eq!(found("/w/repo/src"), Some(PathBuf::from("/w/repo")));
        assert_eq!(
            found("/w/repo/nested/deeper"),
            Some(PathBuf::from("/w/repo/nested"))
        );
        assert_eq!(found("/w/repository"), None);
        assert_eq!(found("/elsewhere"), None);
    }

    #[test]
    fn a_directory_climbing_out_of_a_worktree_marks_the_one_it_lands_in() {
        let worktrees = [
            watched("/nowhere-real/repo"),
            watched("/nowhere-real/other"),
        ];
        let found = |written: &str| {
            deepest_worktree(&spellings(Path::new(written)), worktrees.iter()).map(Path::to_owned)
        };
        assert_eq!(
            found("/nowhere-real/repo/../other"),
            Some(PathBuf::from("/nowhere-real/other"))
        );
        assert_eq!(found("/nowhere-real/repo/../elsewhere"), None);
    }

    #[test]
    fn a_worktree_reached_through_a_link_is_matched_by_its_resolved_root() {
        let linked = WatchedFolder {
            folder: PathBuf::from("/link/repo"),
            resolved: Some(PathBuf::from("/real/place/repo")),
        };
        let worktrees = [linked, watched("/real")];
        let found = deepest_worktree(&[PathBuf::from("/real/place/repo/src")], worktrees.iter());
        assert_eq!(found, Some(Path::new("/link/repo")));
    }
}
