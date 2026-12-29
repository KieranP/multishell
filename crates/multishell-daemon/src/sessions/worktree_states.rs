//! The dot a report naming only a directory leaves on the deepest watched
//! worktree holding it, told to each connection that sent a git watch order.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::path_id::path_as_id;
use multishell_subprocess::process_group::is_pid_in_use;
use tokio::sync::mpsc;

use super::agent_states::AgentState;
use super::state_news::{news_of, news_of_processes_gone, reported_pid, state_detail};
use super::state_wakes::StateWakes;
use super::watched_folders::{
    LinkResolver, ResolvedLinks, WatchedFolder, deepest_worktree, with_known_links,
};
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

struct Watcher {
    connection: ConnectionId,
    queue: mpsc::UnboundedSender<Frame>,
    worktrees: Vec<WatchedFolder>,
}

#[derive(Default)]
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
    resolver: LinkResolver,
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
                let spellings = self.resolver.spellings(directory, answers).await;
                timing_state_report(async { self.place(report, spellings) }).await;
            }
            WorktreeMessage::Watch {
                connection,
                frames,
                folders,
            } => {
                let watched = self.watchers.iter().flat_map(|it| &it.worktrees);
                let worktrees = with_known_links(folders, watched);
                self.resolver.resolve_unknown(&worktrees, answers);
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

    fn keep_links(&mut self, links: ResolvedLinks) {
        self.resolver.note_answered(&links.folder);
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
            || (self.resolver.is_waiting() && self.worktree_holding(&spellings).is_none());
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
            state.change_and_stamp(now, AgentState::mark_seen);
            Vec::new()
        });
    }

    fn clear(&mut self, worktree: &Path) {
        let Some(index) = self.entries.iter().position(|(it, _)| it == worktree) else {
            return;
        };
        let now = ContinuousInstant::now();
        self.change_entry(index, now, |state| {
            state.change_and_stamp(now, AgentState::clear_state);
            Vec::new()
        });
        self.plan(now);
    }

    /// Entries stay a subset of the worktrees someone watches, or last watched.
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
        let is_seen = self.is_seen(&worktree);
        let index = match self.entries.iter().position(|(it, _)| *it == worktree) {
            Some(index) => index,
            None => {
                self.entries.push((worktree, AgentState::of_worktree()));
                self.entries.len() - 1
            }
        };
        self.change_entry(index, now, |state| {
            let note =
                state.change_and_stamp(now, |state| state.apply_report(report, pid, is_seen));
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
        if due.sweeps {
            for index in 0..self.entries.len() {
                self.change_entry(index, now, |state| {
                    state.change_and_stamp(now, |state| state.remove_failed_workers(now));
                    Vec::new()
                });
            }
        }
        self.plan(now);
    }

    fn is_seen(&self, worktree: &Path) -> bool {
        self.seen.values().any(|seen| seen == worktree)
    }

    fn sweep_gone_pids(&mut self, now: ContinuousInstant) {
        for index in 0..self.entries.len() {
            let Some((worktree, agent_state)) = self.entries.get(index) else {
                continue;
            };
            let is_seen = self.is_seen(worktree);
            let gone: Vec<i32> = agent_state
                .tracked_pids()
                .into_iter()
                .filter(|pid| !is_pid_in_use(*pid))
                .collect();
            if gone.is_empty() {
                continue;
            }
            self.change_entry(index, now, |state| {
                news_of_processes_gone(state, &gone, is_seen, now)
            });
        }
    }

    fn plan(&mut self, now: ContinuousInstant) {
        let agent_states = self.entries.iter().map(|(_, agent_state)| agent_state);
        let is_tracking = agent_states
            .clone()
            .any(|state| !state.tracked_pids().is_empty());
        let failed_sweep = agent_states
            .filter_map(AgentState::next_failed_worker_sweep)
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
        let Some((worktree, agent_state)) = self.entries.get_mut(index) else {
            return;
        };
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
    (agent_state.shown_state(), state_detail(agent_state, now))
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
        let folders = vec![WatchedFolder::unresolved("/nowhere-real/repo".into())];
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

    async fn sent_before_the_stall_ends(
        sent: &mut mpsc::Receiver<Frame>,
        messages: impl IntoIterator<Item = WorktreeMessage>,
    ) -> Option<Frame> {
        let (queue, received) = mpsc::unbounded_channel();
        let states = WorktreeStates {
            resolver: LinkResolver::asking(links_with_one_stalled),
            ..WorktreeStates::default()
        };
        let running = states.run(received);
        for message in messages {
            assert!(queue.send(message).is_ok());
        }
        tokio::select! {
            () = running => None,
            frame = tokio::time::timeout(STALL / 2, sent.recv()) => frame.ok().flatten(),
        }
    }

    #[tokio::test]
    async fn a_folder_that_does_not_answer_leaves_a_report_in_another_marked_at_once() {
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

        let marked = sent_before_the_stall_ends(&mut sent, [watching, reporting]).await;

        let Some(Frame::Event(Event::WorktreeChanged { worktree, .. })) = marked else {
            panic!("no worktree was marked in time");
        };
        assert_eq!(worktree, Path::new("/link/repo"));
    }

    #[tokio::test]
    async fn reports_from_a_folder_that_does_not_answer_leave_one_in_another_marked_at_once() {
        let (watching, _, mut sent) = watching("/link/repo");
        let reporting = |state, directory: &str| WorktreeMessage::Report {
            report: Box::new(SessionStateReport::new(state)),
            directory: directory.into(),
        };
        let stalled = || reporting(ReportedState::Attention, "/elsewhere/stalled");
        let answering = reporting(ReportedState::Running, "/link/repo");
        let messages = [watching, stalled(), stalled(), stalled(), answering];

        let marked = sent_before_the_stall_ends(&mut sent, messages).await;

        let Some(Frame::Event(Event::WorktreeChanged { state, .. })) = marked else {
            panic!("no worktree was marked in time");
        };
        assert_eq!(state, Some(SessionState::Running));
    }
}
