//! The dot a report naming only a directory leaves on the deepest watched
//! worktree holding it, told to each connection that sent a git watch order.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::path_id::path_as_id;
use multishell_subprocess::process_group::is_pid_in_use;
use tokio::sync::mpsc;

use super::agent_states::AgentState;
use super::session_state::{detail, news_of, reported_pid};
use super::state_wakes::StateWakes;
use crate::blocking_work::on_blocking_thread;
use crate::connection::ConnectionId;
use crate::control::SessionStateReport;
use crate::protocol::{Event, Frame, SessionState, StateDetail, StateNews};
use crate::timed_wait::sleep_until;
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
        folders: Vec<PathBuf>,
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
/// where it resolves and its volume has answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WatchedFolder {
    folder: PathBuf,
    resolved: Option<PathBuf>,
}

impl WatchedFolder {
    fn roots(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.folder.as_path()).chain(self.resolved.as_deref())
    }
}

struct ResolvedLinks {
    folder: PathBuf,
    resolved: Option<PathBuf>,
}

/// Asks the disk.
fn resolved_links(folder: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(folder).ok()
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
    queue: mpsc::UnboundedSender<Frame>,
    worktrees: Vec<WatchedFolder>,
}

pub(super) struct WorktreeStates {
    entries: Vec<(PathBuf, AgentState)>,
    watchers: Vec<Watcher>,
    /// Kept apart from the watchers, as a connection may say it before its
    /// first watch order lands.
    seen: HashMap<ConnectionId, PathBuf>,
    /// Reports that came while no connection watched, as before the app's first order, or that only
    /// a folder still being resolved may hold.
    unplaced: Vec<(Box<SessionStateReport>, Vec<PathBuf>)>,
    wakes: StateWakes,
    /// Each on a thread of its own, so a mount that has stopped answering holds up nothing else.
    being_resolved: HashSet<PathBuf>,
    resolve_links: fn(&Path) -> Option<PathBuf>,
}

impl Default for WorktreeStates {
    fn default() -> WorktreeStates {
        WorktreeStates {
            entries: Vec::new(),
            watchers: Vec::new(),
            seen: HashMap::new(),
            unplaced: Vec::new(),
            wakes: StateWakes::default(),
            being_resolved: HashSet::new(),
            resolve_links: resolved_links,
        }
    }
}

/// Hands on to `frames`, whose app may take none until its connection is ended for it, with
/// nobody else's dots held up meanwhile.
fn queue_before(frames: mpsc::Sender<Frame>) -> mpsc::UnboundedSender<Frame> {
    let (queue, mut queued) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(frame) = queued.recv().await {
            if frames.send(frame).await.is_err() {
                return;
            }
        }
    });
    queue
}

/// How long a report's directory may take to resolve before the messages behind it go on.
const LINKS_PATIENCE: Duration = Duration::from_millis(250);

/// The most reports kept for a watch that has not come; the oldest go first.
const UNPLACED_REPORTS_KEPT: usize = 64;

/// What a worktree's dot showed, to tell a change.
type Shown = (Option<SessionState>, StateDetail);

impl WorktreeStates {
    pub(super) async fn run(mut self, mut messages: mpsc::UnboundedReceiver<WorktreeMessage>) {
        let (answers, mut answered) = mpsc::unbounded_channel();
        loop {
            tokio::select! {
                message = messages.recv() => match message {
                    Some(message) => self.take(message, &answers).await,
                    None => return,
                },
                Some(links) = answered.recv() => self.keep_links(links),
                () = sleep_until(self.wakes.timer_deadline()) => self.wake(),
            }
        }
    }

    async fn take(
        &mut self,
        message: WorktreeMessage,
        answers: &mpsc::UnboundedSender<ResolvedLinks>,
    ) {
        match message {
            WorktreeMessage::Report { report, directory } => {
                let spellings = self.spellings(directory, answers).await;
                timing_state_report(async { self.place(report, spellings) }).await;
            }
            WorktreeMessage::Watch {
                connection,
                frames,
                folders,
            } => {
                let worktrees = self.with_known_links(folders);
                self.resolve_unknown(&worktrees, answers);
                self.watch(connection, frames, worktrees);
            }
            WorktreeMessage::Seen {
                connection,
                worktree,
            } => self.see(connection, worktree),
            WorktreeMessage::Clear(worktree) => self.clear(&worktree),
            WorktreeMessage::Forget(connection) => {
                self.seen.remove(&connection);
                self.watchers
                    .retain(|watcher| watcher.connection != connection);
                // A host's app that dropped off is told what stands as it comes back.
                if !self.watchers.is_empty() {
                    self.forget_unwatched();
                }
            }
        }
    }

    /// A report's directory as written, `..` taken by spelling, and resolved: an agent may give
    /// either. One that takes too long is taken as written, and resolved once it answers.
    async fn spellings(
        &mut self,
        directory: PathBuf,
        answers: &mpsc::UnboundedSender<ResolvedLinks>,
    ) -> Vec<PathBuf> {
        let written = path_as_id(&directory);
        if self.being_resolved.contains(&directory) {
            return vec![written];
        }
        let (resolve_links, folder) = (self.resolve_links, directory.clone());
        // Off this thread, which every session runs on.
        let mut resolving = Box::pin(on_blocking_thread(move || resolve_links(&folder)));
        if let Ok(resolved) = tokio::time::timeout(LINKS_PATIENCE, &mut resolving).await {
            return std::iter::once(written)
                .chain(resolved.ok().flatten())
                .collect();
        }
        self.being_resolved.insert(directory.clone());
        let answers = answers.clone();
        tokio::spawn(async move {
            let _states_gone = answers.send(ResolvedLinks {
                resolved: resolving.await.ok().flatten(),
                folder: directory,
            });
        });
        vec![written]
    }

    fn with_known_links(&self, folders: Vec<PathBuf>) -> Vec<WatchedFolder> {
        let known: HashMap<&Path, &Path> = self
            .watchers
            .iter()
            .flat_map(|watcher| &watcher.worktrees)
            .filter_map(|it| Some((it.folder.as_path(), it.resolved.as_deref()?)))
            .collect();
        folders
            .into_iter()
            .map(|folder| WatchedFolder {
                resolved: known.get(folder.as_path()).map(|it| it.to_path_buf()),
                folder,
            })
            .collect()
    }

    fn resolve_unknown(
        &mut self,
        worktrees: &[WatchedFolder],
        answers: &mpsc::UnboundedSender<ResolvedLinks>,
    ) {
        for worktree in worktrees.iter().filter(|it| it.resolved.is_none()) {
            let folder = worktree.folder.clone();
            if !self.being_resolved.insert(folder.clone()) {
                continue;
            }
            let (resolve_links, answers) = (self.resolve_links, answers.clone());
            tokio::task::spawn_blocking(move || {
                let resolved = resolve_links(&folder);
                let _states_gone = answers.send(ResolvedLinks { folder, resolved });
            });
        }
    }

    fn keep_links(&mut self, links: ResolvedLinks) {
        self.being_resolved.remove(&links.folder);
        let watched = self.watchers.iter_mut().flat_map(|it| &mut it.worktrees);
        for worktree in watched.filter(|it| it.folder == links.folder) {
            worktree.resolved.clone_from(&links.resolved);
        }
        if let Some(resolved) = links.resolved {
            let written = path_as_id(&links.folder);
            for (_, spellings) in &mut self.unplaced {
                if spellings.contains(&written) && !spellings.contains(&resolved) {
                    spellings.push(resolved.clone());
                }
            }
        }
        self.place_held();
    }

    fn place_held(&mut self) {
        for (report, spellings) in std::mem::take(&mut self.unplaced) {
            self.place(report, spellings);
        }
    }

    fn place(&mut self, report: Box<SessionStateReport>, spellings: Vec<PathBuf>) {
        let may_be_placed_later = self.watchers.is_empty()
            || (!self.being_resolved.is_empty() && self.worktree_holding(&spellings).is_none());
        if !may_be_placed_later {
            return self.take_report(&report, &spellings);
        }
        if self.unplaced.len() == UNPLACED_REPORTS_KEPT {
            self.unplaced.remove(0);
        }
        self.unplaced.push((report, spellings));
    }

    fn worktree_holding(&self, spellings: &[PathBuf]) -> Option<&Path> {
        let watched = self.watchers.iter().flat_map(|watcher| &watcher.worktrees);
        deepest_worktree(spellings, watched)
    }

    /// A new watcher hears what already stands on its worktrees, and that
    /// those it no longer watches stand clear.
    fn watch(
        &mut self,
        connection: ConnectionId,
        frames: mpsc::Sender<Frame>,
        worktrees: Vec<WatchedFolder>,
    ) {
        let mut watchers = self.watchers.iter();
        let earlier = watchers.position(|it| it.connection == connection);
        let (queue, watched_before) = match earlier.map(|index| self.watchers.remove(index)) {
            Some(earlier) => (earlier.queue, earlier.worktrees),
            None => (queue_before(frames), Vec::new()),
        };
        let is_wanted = |folder: &Path| worktrees.iter().any(|it| it.folder == folder);
        for dropped in watched_before.iter().filter(|it| !is_wanted(&it.folder)) {
            let _gone = queue.send(changed(&dropped.folder, None, StateDetail::default()));
        }
        let now = ContinuousInstant::now();
        for (worktree, agent_state) in &self.entries {
            if is_wanted(worktree) {
                let (state, detail) = shown(agent_state, now);
                let _gone = queue.send(changed(worktree, state, detail));
            }
        }
        self.watchers.push(Watcher {
            connection,
            queue,
            worktrees,
        });
        self.forget_unwatched();
        self.place_held();
    }

    /// A worktree looked at loses its Done, as a pane with the keyboard does.
    fn see(&mut self, connection: ConnectionId, worktree: Option<PathBuf>) {
        let Some(worktree) = worktree else {
            self.seen.remove(&connection);
            return;
        };
        self.seen.insert(connection, worktree.clone());
        let Some(index) = self.entries.iter().position(|(it, _)| *it == worktree) else {
            return;
        };
        let now = ContinuousInstant::now();
        self.change_entry(index, now, |state| {
            state.mutate(now, AgentState::mark_seen);
            Vec::new()
        });
    }

    fn clear(&mut self, worktree: &Path) {
        let Some(index) = self.entries.iter().position(|(it, _)| it == worktree) else {
            return;
        };
        let now = ContinuousInstant::now();
        self.change_entry(index, now, |state| {
            state.mutate(now, AgentState::clear_key);
            Vec::new()
        });
        self.plan(now);
    }

    /// Keys stay a subset of the worktrees someone watches, or last watched.
    fn forget_unwatched(&mut self) {
        let watched: Vec<&Path> = self
            .watchers
            .iter()
            .flat_map(|watcher| &watcher.worktrees)
            .map(|watched| watched.folder.as_path())
            .collect();
        self.entries
            .retain(|(worktree, _)| watched.contains(&worktree.as_path()));
    }

    fn take_report(&mut self, report: &SessionStateReport, spellings: &[PathBuf]) {
        let Some(worktree) = self.worktree_holding(spellings).map(Path::to_owned) else {
            return;
        };
        let now = ContinuousInstant::now();
        let pid = reported_pid(report);
        if report.may_have_unswept_shells() {
            self.sweep_gone_pids(now);
        }
        let index = match self.entries.iter().position(|(it, _)| *it == worktree) {
            Some(index) => index,
            None => {
                self.entries.push((worktree, AgentState::of_worktree()));
                self.entries.len() - 1
            }
        };
        let is_seen = self.is_seen(index);
        self.change_entry(index, now, |state| {
            let note = state.mutate(now, |state| state.apply_report(report, pid, is_seen));
            let news = note.and_then(|note| news_of(note, report.is_silent));
            news.into_iter().collect()
        });
        self.plan(now);
    }

    fn wake(&mut self) {
        let now = ContinuousInstant::now();
        let due = self.wakes.take_due(now);
        if due.polls {
            self.sweep_gone_pids(now);
        }
        if due.sweeps
            && let Some(cutoff) = now.checked_sub(super::agent_states::FAILED_WORKER_LINGERING)
        {
            for index in 0..self.entries.len() {
                self.change_entry(index, now, |state| {
                    state.mutate(now, |state| state.remove_failed_workers(cutoff));
                    Vec::new()
                });
            }
        }
        self.plan(now);
    }

    fn is_seen(&self, index: usize) -> bool {
        self.seen
            .values()
            .any(|seen| *seen == self.entries[index].0)
    }

    fn sweep_gone_pids(&mut self, now: ContinuousInstant) {
        for index in 0..self.entries.len() {
            let is_seen = self.is_seen(index);
            let gone: Vec<i32> = self.entries[index]
                .1
                .tracked_pids()
                .into_iter()
                .filter(|pid| !is_pid_in_use(*pid))
                .collect();
            if gone.is_empty() {
                continue;
            }
            self.change_entry(index, now, |state| {
                let notes = state.note_processes_gone(&gone, is_seen, now).into_iter();
                notes.filter_map(|note| news_of(note, false)).collect()
            });
        }
    }

    fn plan(&mut self, now: ContinuousInstant) {
        let agent_states = self.entries.iter().map(|(_, agent_state)| agent_state);
        let is_tracking = agent_states
            .clone()
            .any(|state| !state.tracked_pids().is_empty());
        let failed_sweep = agent_states
            .filter_map(|state| {
                state.next_failed_worker_sweep(super::agent_states::FAILED_WORKER_LINGERING)
            })
            .min();
        self.wakes.plan(is_tracking, failed_sweep, now);
    }

    /// Tells every watcher of the worktree what `change` moved, then the news it returned.
    fn change_entry(
        &mut self,
        index: usize,
        now: ContinuousInstant,
        change: impl FnOnce(&mut AgentState) -> Vec<StateNews>,
    ) {
        let (worktree, agent_state) = &mut self.entries[index];
        let before = shown(agent_state, now);
        let news = change(agent_state);
        let (state, detail) = shown(agent_state, now);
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
                let _gone = watcher.queue.send(frame.clone());
            }
        }
    }
}

fn shown(agent_state: &AgentState, now: ContinuousInstant) -> Shown {
    (agent_state.shown_state(), detail(agent_state, now))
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
    use crate::control::ReportedState;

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
            deepest_worktree(&[path_as_id(Path::new(written))], worktrees.iter())
                .map(Path::to_owned)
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

    fn watching(folder: &str) -> (WorktreeMessage, ConnectionId, mpsc::Receiver<Frame>) {
        let connection = ConnectionId::next();
        let (frames, sent) = mpsc::channel(16);
        let folders = vec![folder.into()];
        let message = WorktreeMessage::Watch {
            connection,
            frames,
            folders,
        };
        (message, connection, sent)
    }

    #[tokio::test]
    async fn a_worktrees_state_outlives_the_last_connection_and_is_told_to_the_next() {
        let (messages, received) = mpsc::unbounded_channel();
        let running = WorktreeStates::default().run(received);
        let (first, connection, _sent) = watching("/nowhere-real/repo");
        let (next, _, mut sent) = watching("/nowhere-real/repo");
        let reporting = WorktreeMessage::Report {
            report: Box::new(SessionStateReport::new(ReportedState::Attention)),
            directory: "/nowhere-real/repo".into(),
        };
        for message in [first, reporting, WorktreeMessage::Forget(connection), next] {
            assert!(messages.send(message).is_ok());
        }

        let told = tokio::select! {
            () = running => None,
            told = tokio::time::timeout(STALL, sent.recv()) => told.ok().flatten(),
        };

        assert!(
            matches!(
                told,
                Some(Frame::Event(Event::WorktreeChanged {
                    state: Some(SessionState::Waiting),
                    ..
                }))
            ),
            "{told:?}"
        );
    }

    #[tokio::test]
    async fn an_app_that_takes_no_frames_holds_up_no_other_apps_dots() {
        let (messages, received) = mpsc::unbounded_channel();
        let running = WorktreeStates::default().run(received);
        let (full, _never_read) = mpsc::channel(1);
        let stalled = WorktreeMessage::Watch {
            connection: ConnectionId::next(),
            frames: full,
            folders: vec!["/nowhere-real/repo".into()],
        };
        let (watching, _, mut sent) = watching("/nowhere-real/repo");
        let reports = [
            ReportedState::Running,
            ReportedState::Attention,
            ReportedState::Running,
        ];
        let reporting = reports.map(|state| WorktreeMessage::Report {
            report: Box::new(SessionStateReport::new(state)),
            directory: "/nowhere-real/repo".into(),
        });
        for message in [stalled, watching].into_iter().chain(reporting) {
            assert!(messages.send(message).is_ok());
        }

        let mut told = Vec::new();
        let hearing = async {
            while told.len() < reports.len() {
                if let Some(Frame::Event(Event::WorktreeChanged { state, .. })) = sent.recv().await
                {
                    told.extend(state);
                }
            }
        };
        tokio::select! {
            () = running => {}
            _ = tokio::time::timeout(STALL, hearing) => {}
        }

        let running = SessionState::Running;
        assert_eq!(told, [running, SessionState::Waiting, running]);
    }

    async fn state_after_its_last_shell_ends(looked_at: Option<PathBuf>) -> Option<SessionState> {
        let mut shell = std::process::Command::new("true").spawn().unwrap();
        shell.wait().unwrap();
        let mut states = WorktreeStates::default();
        let (frames, _sent) = mpsc::channel(16);
        let connection = ConnectionId::next();
        let folders = vec![watched("/nowhere-real/repo")];
        states.watch(connection, frames, folders);
        states.see(connection, looked_at);
        let stopped = SessionStateReport {
            background_shells: Some(vec![shell.id().cast_signed()]),
            ..SessionStateReport::new(ReportedState::Done)
        };
        states.take_report(&stopped, &["/nowhere-real/repo".into()]);
        assert_eq!(
            states.entries[0].1.shown_state(),
            Some(SessionState::Running)
        );

        states.sweep_gone_pids(ContinuousInstant::now());

        states.entries[0].1.shown_state()
    }

    #[tokio::test]
    async fn a_worktree_being_looked_at_shows_no_done_as_its_last_background_shell_ends() {
        let shown = state_after_its_last_shell_ends(Some("/nowhere-real/repo".into())).await;
        assert_eq!(shown, None);
    }

    #[tokio::test]
    async fn a_worktree_nobody_looks_at_shows_done_as_its_last_background_shell_ends() {
        let shown = state_after_its_last_shell_ends(None).await;
        assert_eq!(shown, Some(SessionState::Done));
    }

    fn links_with_one_stalled(folder: &Path) -> Option<PathBuf> {
        if folder.ends_with("stalled") {
            std::thread::sleep(STALL);
        }
        Some(PathBuf::from("/real").join(folder.file_name()?))
    }

    const STALL: std::time::Duration = std::time::Duration::from_secs(3);

    #[tokio::test]
    async fn a_folder_that_does_not_answer_leaves_a_report_in_another_marked_at_once() {
        let (messages, received) = mpsc::unbounded_channel();
        let states = WorktreeStates {
            resolve_links: links_with_one_stalled,
            ..WorktreeStates::default()
        };
        let running = states.run(received);
        let (frames, mut sent) = mpsc::channel(16);
        let watching = WorktreeMessage::Watch {
            connection: ConnectionId::next(),
            frames,
            folders: vec!["/link/stalled".into(), "/link/repo".into()],
        };
        let reporting = WorktreeMessage::Report {
            report: Box::new(SessionStateReport::new(ReportedState::Running)),
            directory: "/real/repo/src".into(),
        };
        for message in [watching, reporting] {
            assert!(messages.send(message).is_ok());
        }

        let marked = tokio::select! {
            () = running => None,
            marked = tokio::time::timeout(STALL / 2, sent.recv()) => marked.ok().flatten(),
        };

        let Some(Frame::Event(Event::WorktreeChanged { worktree, .. })) = marked else {
            panic!("no worktree was marked in time");
        };
        assert_eq!(worktree, Path::new("/link/repo"));
    }

    #[tokio::test]
    async fn reports_from_a_folder_that_does_not_answer_leave_one_in_another_marked_at_once() {
        let (messages, received) = mpsc::unbounded_channel();
        let states = WorktreeStates {
            resolve_links: links_with_one_stalled,
            ..WorktreeStates::default()
        };
        let running = states.run(received);
        let (watching, _, mut sent) = watching("/link/repo");
        let reporting = |state, directory: &str| WorktreeMessage::Report {
            report: Box::new(SessionStateReport::new(state)),
            directory: directory.into(),
        };
        let stalled = || reporting(ReportedState::Attention, "/elsewhere/stalled");
        let answering = reporting(ReportedState::Running, "/link/repo");
        for message in [watching, stalled(), stalled(), stalled(), answering] {
            assert!(messages.send(message).is_ok());
        }

        let marked = tokio::select! {
            () = running => None,
            marked = tokio::time::timeout(STALL / 2, sent.recv()) => marked.ok().flatten(),
        };

        let Some(Frame::Event(Event::WorktreeChanged { state, .. })) = marked else {
            panic!("no worktree was marked in time");
        };
        assert_eq!(state, Some(SessionState::Running));
    }
}
