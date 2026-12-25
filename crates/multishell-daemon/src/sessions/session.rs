use std::collections::VecDeque;
use std::ffi::OsString;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_core::process_log::{log_error, log_program_report};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::terminal::TerminalSize;
use multishell_subprocess::launch::{Launch, spawn_in_pty};
use multishell_subprocess::login_shell::{installed_shell, login_shell};
use multishell_subprocess::process_group::{
    KILL_AFTER_HANG_UP, hang_up_group, is_pid_in_use, kill_group,
};
use multishell_subprocess::program_exit::{Child, ProgramExit, wait_for_exit};
use tokio::io::AsyncWriteExt;
use tokio::net::unix::pipe;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::history_compression::HistoryCompression;
use super::login_program::{program_group, under_login};
use super::named_images::{NamedImages, OutputPiece};
use super::password_prompt::PasswordPrompt;
use super::screen::{ClipboardQuestion, FORM_FEED, RESET, Screen, ScreenEvent};
use super::session_environment::{SessionAccess, session_environment, variable};
use super::session_output::SessionOutput;
use super::session_state::StateKeeper;
use super::state_wakes::StateWakes;
use super::working_directory::{ReportedDirectory, reported_directory};
use super::{Registry, SessionCommand};
use crate::connection::ConnectionId;
use crate::control::wire_uuid;
use crate::protocol::requests::{Attach, Request};
use crate::protocol::{
    ActionRun, Event, Frame, ReplyMessage, RequestFailure, RequestId, SessionId, SessionLaunch,
    SessionProgram, SessionSummary, StateNews,
};
use crate::pty;
use crate::shell_integration::{
    ActionTab, IntegrationFiles, ShellStart, action_then_shell, command_then_shell, shell_start,
};
use crate::timed_wait::KeptTimer;
use crate::work_recording::timing_state_report;

/// After the program exits, output its last writes left in the pty arrives
/// within this; past it, a background job holding the pty keeps it open.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);
/// All of the last output, for a job that never goes quiet. The ended program left at most
/// a few batches, which a slow link still takes in this.
const LONGEST_LAST_OUTPUT: Duration = Duration::from_secs(5);
/// The screen's answers held for a program that does not read them; past it, more are dropped.
const MOST_UNREAD_ANSWERS: usize = 1024 * 1024;
/// The daemon's own, from a terminal other than the one the session is in.
const OTHER_TERMINALS_VARIABLES: &[&str] = &["VTE_VERSION"];

struct Subscriber {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
}

pub(super) struct Session {
    id: SessionId,
    pane: Uuid,
    pid: i32,
    is_under_login: bool,
    /// Taken by `run`, which awaits its exit.
    child: Option<Child>,
    /// As a pipe's sender, which is watched for room to write alone: `output` reads a copy of
    /// it, and a wake here for what comes would be one for each KB.
    controller: pipe::Sender,
    /// `None` once its program has ended or every holder of the pty's other side closed it.
    output: Option<SessionOutput>,
    screen: Screen,
    named_images: NamedImages,
    history_compression: HistoryCompression,
    subscribers: Vec<Subscriber>,
    /// Keys, pastes and the screen's answers not yet taken by the pty.
    pending_input: VecDeque<u8>,
    /// The bytes of the screen's answers queued since `pending_input` was last empty.
    unread_answers: usize,
    is_closing: bool,
    exit: Option<ProgramExit>,
    keeper: StateKeeper,
    wakes: StateWakes,
    /// The title and directory; the keeper fills in the rest as it is sent.
    summary: SessionSummary,
    action: Option<ActionProgress>,
    /// Where the subscribers were last told the agent at the prompt runs.
    told_agent_directory: Option<PathBuf>,
    password_prompt: PasswordPrompt,
    /// The clients showing it in the pane they are looked at in.
    seen_by: Vec<ConnectionId>,
    /// What each client that said so says of its pane being on screen.
    visibility: Vec<(ConnectionId, bool)>,
}

/// An action's run; its first end mark is its wrapper's, the shell after it
/// marking only its own commands.
#[derive(Clone, Copy)]
enum ActionProgress {
    Running { since: ContinuousInstant },
    Ended,
}

impl ActionProgress {
    fn at(self, now: ContinuousInstant) -> ActionRun {
        match self {
            ActionProgress::Running { since } => ActionRun::Running {
                age: now.saturating_duration_since(since),
            },
            ActionProgress::Ended => ActionRun::Ended,
        }
    }
}

impl Session {
    /// Spawns the program in a new pty; the session runs once `run` is awaited.
    pub(super) fn start(
        id: SessionId,
        launch: &SessionLaunch,
        has_directory: bool,
        access: SessionAccess<'_>,
    ) -> io::Result<Session> {
        let mut screen = Screen::new(launch.size).map_err(io::Error::other)?;
        if let Some(colors) = &launch.colors {
            screen.set_colors(colors).map_err(io::Error::other)?;
        }
        screen.set_rules(&launch.rules).map_err(io::Error::other)?;
        let mut named_images = NamedImages::default();
        named_images.set_rules(&launch.rules);
        let start = program(launch, access.integration);
        let directory = has_directory.then_some(launch.directory.as_path());
        let environment = session_environment(launch, access, &start.environment, directory);
        if let Some(term) = variable("TERM", &environment) {
            let _untold_where_too_long = screen.set_name(&term.to_string_lossy());
        }
        // As Ghostty does: a tab outlives its folder's drive being unmounted.
        let directory = directory.unwrap_or(Path::new("."));
        let spawn = |start: &ShellStart| spawn(start, directory, &environment, launch.size);
        let home = variable("HOME", &launch.environment);
        let is_shell = !matches!(launch.runs, SessionProgram::Command(_));
        // A sandbox refuses `login`, a setuid program, and the shell can do without it.
        let login = is_shell
            .then(|| under_login(&start, home.as_deref()))
            .flatten()
            .and_then(|login| spawn(&login).ok());
        let is_under_login = login.is_some();
        let (controller, child) = login.map_or_else(|| spawn(&start), Ok)?;
        let output = SessionOutput::start(controller.try_clone()?)?;
        let controller = pipe::Sender::from_owned_fd_unchecked(controller)?;
        Ok(Session {
            id,
            pane: launch.pane,
            pid: child.pid,
            is_under_login,
            child: Some(child),
            controller,
            output: Some(output),
            screen,
            named_images,
            history_compression: HistoryCompression::new(launch.rules.compresses_scrollback),
            subscribers: Vec::new(),
            pending_input: VecDeque::new(),
            unread_answers: 0,
            is_closing: false,
            exit: None,
            keeper: StateKeeper::new(launch.agent.clone()),
            wakes: StateWakes::default(),
            summary: SessionSummary::default(),
            action: matches!(launch.runs, SessionProgram::ActionScript(_)).then(|| {
                ActionProgress::Running {
                    since: ContinuousInstant::now(),
                }
            }),
            told_agent_directory: None,
            password_prompt: PasswordPrompt::default(),
            seen_by: Vec::new(),
            visibility: Vec::new(),
        })
    }

    pub(super) fn pid(&self) -> i32 {
        self.pid
    }

    /// Runs until the program exits and the session is closed. An exited
    /// session stays to be attached to, so an exit before the attach is seen.
    pub(super) async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<SessionCommand>,
        registry: Registry,
    ) {
        let child = self.child.take();
        // A task of its own, as each look at a wait asks the kernel, and this loop turns often.
        let mut exit = tokio::task::spawn_local(async move {
            match child {
                Some(child) => wait_for_exit(child).await,
                None => Err(io::Error::other("the session's program was taken")),
            }
        });
        let mut kill_deadline: Option<Instant> = None;
        let mut kill_timer = KeptTimer::default();
        let mut state_timer = KeptTimer::default();
        let mut prompt_timer = KeptTimer::default();
        let mut compression_timer = KeptTimer::default();
        let ended = loop {
            let wants_to_write = !self.pending_input.is_empty();
            tokio::select! {
                batch = next_batch(self.output.as_mut()), if self.output.is_some() => match batch {
                    Some(batch) => self.take_output(batch).await,
                    None => self.output = None,
                },
                written = self.controller.write(self.pending_input.as_slices().0),
                    if wants_to_write =>
                {
                    match written {
                        Ok(count) => self.note_input_taken(count),
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => self.note_input_taken(self.pending_input.len()),
                    }
                }
                // Once closing, nothing a client sends matters to the session.
                command = commands.recv(), if !self.is_closing => match command {
                    Some(SessionCommand::Close) | None => {
                        self.close();
                        kill_deadline = Some(Instant::now() + KILL_AFTER_HANG_UP);
                    }
                    Some(command) => self.obey(command).await,
                },
                () = kill_timer.sleep_until(kill_deadline) => {
                    kill_group(self.program_group());
                    kill_group(self.pid);
                    kill_deadline = None;
                }
                () = state_timer.sleep_until(self.wakes.timer_deadline()) => self.wake().await,
                () = prompt_timer.sleep_until(self.password_prompt.next_check()) => {
                    self.check_password_prompt().await;
                }
                () = compression_timer.sleep_until(self.history_compression.next_step()) => {
                    let has_more = self.screen.compress_some_history();
                    self.history_compression.plan_after_step(has_more, Instant::now());
                }
                ended = &mut exit => break ended.unwrap_or_else(|error| Err(error.into())),
            }
        };
        let (exit, may_still_run) = recorded_exit(ended);
        if may_still_run {
            hang_up_then_kill(self.program_group());
        }
        // Set before the drain, so a drop during it signals no reaped pid's group.
        self.exit = Some(exit);
        self.password_prompt.end();
        self.take_last_output(LONGEST_LAST_OUTPUT).await;
        let unfinished = self.named_images.take_held();
        if !unfinished.is_empty() {
            self.pass_on(unfinished).await;
        }
        if let Some(registered) = registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&self.id)
        {
            registered.has_exited = true;
        }
        for subscriber in &self.subscribers {
            let _gone = subscriber.frames.send(self.exit_event(exit)).await;
        }
        while !self.is_closing {
            match commands.recv().await {
                Some(SessionCommand::Close) | None => self.is_closing = true,
                Some(command) => self.obey(command).await,
            }
        }
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
        // An attach sent while the session closed still gets its answer.
        while let Ok(command) = commands.try_recv() {
            if let SessionCommand::Attach {
                request, frames, ..
            } = command
            {
                let refusal = Frame::Reply(ReplyMessage {
                    id: request,
                    result: Err(RequestFailure::NoSuchSession(self.id)),
                });
                let _gone = frames.send(refusal).await;
            }
        }
    }

    fn exit_event(&self, exit: ProgramExit) -> Frame {
        let is_hidden = self.is_under_login && exit == ProgramExit::Code(0);
        Frame::Event(Event::SessionExited {
            session: self.id,
            exit: (!is_hidden).then_some(exit),
        })
    }

    /// A signal to `login` alone would leave the shell to end behind its back.
    fn program_group(&self) -> i32 {
        match self.is_under_login {
            true => program_group(self.pid),
            false => self.pid,
        }
    }

    async fn obey(&mut self, command: SessionCommand) {
        match command {
            SessionCommand::Attach {
                connection,
                request,
                frames,
            } => self.attach(connection, request, frames).await,
            SessionCommand::Detach { connection } => {
                self.subscribers
                    .retain(|subscriber| subscriber.connection != connection);
                self.set_visible(connection, None);
                self.set_seen(connection, false).await;
            }
            SessionCommand::SetSeen {
                connection,
                is_seen,
            } => self.set_seen(connection, is_seen).await,
            SessionCommand::SetVisible {
                connection,
                is_visible,
            } => self.set_visible(connection, Some(is_visible)),
            SessionCommand::SetColors(colors) => {
                let report = self.screen.set_colors(&colors).unwrap_or_default();
                self.queue_input(report);
            }
            SessionCommand::SetRules(rules) => {
                let _unchanged = self.screen.set_rules(&rules);
                self.named_images.set_rules(&rules);
                self.history_compression
                    .turn(rules.compresses_scrollback, Instant::now());
            }
            SessionCommand::ClearState => {
                self.change_state(|keeper, now| {
                    keeper.clear(now);
                    Vec::new()
                })
                .await;
            }
            // One landing after the shell has gone is about nothing that runs.
            SessionCommand::Report(report) => {
                if self.exit.is_none() {
                    timing_state_report(self.change_state(|keeper, now| {
                        keeper.take_report(&report, now, |pid| !is_pid_in_use(pid))
                    }))
                    .await;
                }
            }
            SessionCommand::ReadMemory(answer) => {
                if let Some(memory) = self.screen.memory() {
                    let _asker_gone = answer.send(memory);
                }
            }
            SessionCommand::Input(bytes) => {
                self.password_prompt.note_activity(Instant::now());
                self.queue_input(bytes);
            }
            SessionCommand::Resize(size) => {
                let report = self.screen.resize(size).unwrap_or_default();
                self.history_compression.plan_after_output(Instant::now());
                if self.exit.is_none() {
                    let _unchanged = pty::resize(self.controller.as_fd(), size);
                }
                self.queue_answers(report);
            }
            SessionCommand::ClearScreen => self.clear_screen().await,
            SessionCommand::ResetScreen => self.take_output(RESET.to_vec()).await,
            SessionCommand::Close => self.close(),
        }
    }

    /// Written as output, so every app's copy of the screen clears with it.
    async fn clear_screen(&mut self) {
        let Some(clearing) = self.screen.clearing() else {
            return;
        };
        self.take_output(clearing.output).await;
        if clearing.asks_for_prompt && !self.is_closing && self.exit.is_none() {
            self.pending_input.push_back(FORM_FEED);
        }
    }

    /// The reply, then the snapshot, then the stream, all down one channel, so
    /// the app sees no byte twice and misses none.
    async fn attach(
        &mut self,
        connection: ConnectionId,
        request: RequestId,
        frames: mpsc::Sender<Frame>,
    ) {
        let reply = Frame::Reply(ReplyMessage {
            id: request,
            result: Ok(Attach::reply(self.screen.size())),
        });
        let snapshot = Frame::Snapshot {
            session: self.id,
            bytes: self.screen.snapshot().unwrap_or_else(|error| {
                log_error("taking a terminal's snapshot", &error);
                Vec::new()
            }),
        };
        let summary = self.changed_event(ContinuousInstant::now());
        if frames.send(reply).await.is_err()
            || frames.send(snapshot).await.is_err()
            || frames.send(summary).await.is_err()
        {
            return;
        }
        if self.told_agent_directory.is_some() {
            let _gone = frames.send(self.agent_directory_event()).await;
        }
        if self.password_prompt.is_up() {
            let _gone = frames.send(self.password_prompt_event()).await;
        }
        if let Some(exit) = self.exit {
            let _gone = frames.send(self.exit_event(exit)).await;
            return;
        }
        self.subscribers
            .retain(|subscriber| subscriber.connection != connection);
        self.subscribers.push(Subscriber { connection, frames });
    }

    async fn take_output(&mut self, output: Vec<u8>) {
        self.password_prompt.note_activity(Instant::now());
        for piece in self.named_images.split(output) {
            match piece {
                OutputPiece::AsWritten(output) => self.pass_on(output).await,
                OutputPiece::NamedImage(image) => {
                    for command in image.read(self.named_images.storage_limit()).await {
                        self.pass_on(command).await;
                    }
                }
            }
        }
    }

    /// The output goes out before the change it made, so an app's screen
    /// already shows what its tab's title or dot says.
    async fn pass_on(&mut self, bytes: Vec<u8>) {
        let answers = self.screen.write(&bytes);
        self.history_compression.plan_after_output(Instant::now());
        self.queue_answers(answers);
        if let Some(question) = self.screen.take_clipboard_question()
            && !self.is_closing
        {
            self.ask_for_clipboard(question).await;
        }
        let output = Frame::Output {
            session: self.id,
            bytes,
        };
        self.broadcast(output).await;
        let events = self.screen.take_events();
        if events.is_empty() {
            return;
        }
        let now = ContinuousInstant::now();
        let before = self.summary_at(now);
        let mut news = Vec::new();
        for event in events {
            news.extend(self.note(event, now));
        }
        self.publish(before, news, now).await;
    }

    fn note_input_taken(&mut self, count: usize) {
        self.pending_input.drain(..count);
        if self.pending_input.is_empty() {
            self.unread_answers = 0;
        }
    }

    /// A program that asks and never reads would otherwise fill the memory. Dropped whole, as
    /// part of one would read as keys.
    fn queue_answers(&mut self, answers: Vec<u8>) {
        if self.unread_answers < MOST_UNREAD_ANSWERS {
            self.unread_answers += answers.len();
            self.queue_input(answers);
        }
    }

    fn queue_input(&mut self, bytes: Vec<u8>) {
        if self.is_closing || self.exit.is_some() {
            return;
        }
        if !self.screen.has_linefeed_mode() {
            self.pending_input.extend(bytes);
            return;
        }
        for byte in bytes {
            self.pending_input.push_back(byte);
            if byte == b'\r' {
                self.pending_input.push_back(b'\n');
            }
        }
    }

    /// One app answers, the one last looking at the session before any other,
    /// or the program would hear two answers.
    async fn ask_for_clipboard(&mut self, question: ClipboardQuestion) {
        let looking = self.seen_by.iter().rev().find_map(|seer| {
            let mut subscribers = self.subscribers.iter();
            subscribers.find(|subscriber| subscriber.connection == *seer)
        });
        let asked = Frame::Event(Event::ClipboardRequested {
            session: self.id,
            request: question.request,
        });
        let is_asked = match looking.or(self.subscribers.last()) {
            Some(subscriber) => subscriber.frames.send(asked).await.is_ok(),
            None => false,
        };
        if !is_asked {
            self.queue_answers(question.refusal);
        }
    }

    async fn check_password_prompt(&mut self) {
        if self.password_prompt.check(&self.controller, Instant::now()) {
            self.broadcast(self.password_prompt_event()).await;
        }
    }

    fn note(&mut self, event: ScreenEvent, now: ContinuousInstant) -> Option<StateNews> {
        match event {
            ScreenEvent::Bell => self.keeper.note_activity(now),
            ScreenEvent::Title(title) => {
                self.summary.title = (!title.is_empty()).then_some(title);
                self.keeper.note_activity(now);
            }
            ScreenEvent::Directory(report) => match reported_directory(&report) {
                ReportedDirectory::Path(path) => self.summary.directory = Some(path),
                ReportedDirectory::Unknown => self.summary.directory = None,
                ReportedDirectory::Elsewhere => {}
            },
            ScreenEvent::PromptStarted => self.keeper.note_prompt_started(now),
            ScreenEvent::CommandStarted => self.keeper.note_command_started(now),
            ScreenEvent::CommandFinished(exit_code) => {
                self.keeper.note_command_finished(exit_code, now);
                if let Some(action) = &mut self.action {
                    *action = ActionProgress::Ended;
                }
            }
            ScreenEvent::ProgramStatus(status) => {
                let pid = self.foreground_pid();
                let pane = wire_uuid::text(self.pane);
                let (status_words, logged_pid) = (status.log_line(), pid.unwrap_or(0));
                log_program_report(format!("{pane} {status_words} pid={logged_pid}"));
                return self.keeper.take_program_status(&status, pid, now);
            }
        }
        None
    }

    /// The pty's foreground process group, whose leader is the program in front.
    fn foreground_pid(&self) -> Option<i32> {
        rustix::termios::tcgetpgrp(&self.controller)
            .ok()
            .map(|pid| pid.as_raw_nonzero().get())
    }

    async fn set_seen(&mut self, connection: ConnectionId, is_seen: bool) {
        self.seen_by.retain(|seer| *seer != connection);
        if is_seen {
            self.seen_by.push(connection);
        }
        let is_seen = !self.seen_by.is_empty();
        if self.exit.is_none() {
            self.password_prompt.follow_seen(is_seen, Instant::now());
        }
        self.change_state(|keeper, now| {
            keeper.set_seen(is_seen, now);
            Vec::new()
        })
        .await;
    }

    /// `None` takes back what the client said. The session counts as on screen
    /// while no client has said.
    fn set_visible(&mut self, connection: ConnectionId, is_visible: Option<bool>) {
        self.visibility.retain(|(client, _)| *client != connection);
        self.visibility
            .extend(is_visible.map(|is_visible| (connection, is_visible)));
        let is_visible =
            self.visibility.is_empty() || self.visibility.iter().any(|(_, is_visible)| *is_visible);
        let report = self.screen.set_visible(is_visible).unwrap_or_default();
        self.queue_answers(report);
    }

    /// The poll for gone processes, or the sweep of failed workers, is due.
    async fn wake(&mut self) {
        let due = self.wakes.take_due(ContinuousInstant::now());
        self.change_state(|keeper, now| {
            let mut news = Vec::new();
            if due.polls {
                news = keeper.sweep_gone_pids(now, |pid| !is_pid_in_use(pid));
            }
            if due.sweeps {
                keeper.remove_failed_workers(now);
            }
            news
        })
        .await;
    }

    async fn change_state(
        &mut self,
        change: impl FnOnce(&mut StateKeeper, ContinuousInstant) -> Vec<StateNews>,
    ) {
        let now = ContinuousInstant::now();
        let before = self.summary_at(now);
        let news = change(&mut self.keeper, now);
        self.publish(before, news, now).await;
    }

    /// Tells the subscribers where the summary moved, then what was news,
    /// and sets when the state next wants looking at.
    async fn publish(
        &mut self,
        before: SessionSummary,
        news: Vec<StateNews>,
        now: ContinuousInstant,
    ) {
        let after = self.summary_at(now);
        if after != before {
            self.broadcast(Frame::Event(Event::SessionChanged {
                session: self.id,
                summary: after,
            }))
            .await;
        }
        let directory = self.keeper.agent_directory();
        if directory != self.told_agent_directory.as_deref() {
            self.told_agent_directory = directory.map(Path::to_path_buf);
            self.broadcast(self.agent_directory_event()).await;
        }
        for news in news {
            self.broadcast(Frame::Event(Event::SessionNews {
                session: self.id,
                news,
            }))
            .await;
        }
        let is_tracking = !self.keeper.watched_pids().is_empty() && self.exit.is_none();
        self.wakes
            .plan(is_tracking, self.keeper.next_failed_worker_sweep(), now);
    }

    /// Built at one instant, so two built at the same one differ only where
    /// something moved.
    fn summary_at(&self, now: ContinuousInstant) -> SessionSummary {
        let mut summary = self.summary.clone();
        self.keeper.fill(&mut summary, now);
        summary.action_run = self.action.map(|action| action.at(now));
        summary
    }

    fn changed_event(&self, now: ContinuousInstant) -> Frame {
        Frame::Event(Event::SessionChanged {
            session: self.id,
            summary: self.summary_at(now),
        })
    }

    fn agent_directory_event(&self) -> Frame {
        Frame::Event(Event::AgentDirectoryMoved {
            session: self.id,
            directory: self.told_agent_directory.clone(),
        })
    }

    fn password_prompt_event(&self) -> Frame {
        Frame::Event(Event::PasswordPrompt {
            session: self.id,
            is_up: self.password_prompt.is_up(),
        })
    }

    /// To each subscriber, the last given the frame itself; one whose channel
    /// has gone is dropped. None once closing, so a full one never holds up the kill.
    async fn broadcast(&mut self, frame: Frame) {
        if self.is_closing {
            return;
        }
        let mut gone = Vec::new();
        let frames = std::iter::repeat_n(frame, self.subscribers.len());
        for ((index, subscriber), frame) in self.subscribers.iter().enumerate().zip(frames) {
            if subscriber.frames.send(frame).await.is_err() {
                gone.push(index);
            }
        }
        for index in gone.into_iter().rev() {
            self.subscribers.remove(index);
        }
    }

    /// Until the pty reports its other side closed, goes quiet or has had `longest`.
    async fn take_last_output(&mut self, longest: Duration) {
        let started = Instant::now();
        while started.elapsed() < longest
            && let Some(output) = &mut self.output
        {
            match tokio::time::timeout(OUTPUT_GRACE_AFTER_EXIT, output.next()).await {
                Ok(Some(batch)) => self.take_output(batch).await,
                Ok(None) => break,
                // Quiet may only mean that the thread reading the pty has had no turn.
                Err(_) => output.finish(),
            }
        }
        self.output = None;
    }

    fn close(&mut self) {
        if !self.is_closing {
            self.is_closing = true;
            self.pending_input.clear();
            if self.exit.is_none() {
                hang_up_group(self.program_group());
            }
        }
    }
}

/// In a pty of its own, whose controller comes back with it.
fn spawn(
    start: &ShellStart,
    directory: &Path,
    environment: &[(String, OsString)],
    size: TerminalSize,
) -> io::Result<(OwnedFd, Child)> {
    let (controller, replica) = pty::open(size)?;
    let launch = Launch {
        program: &start.program,
        argument_zero: start.argument_zero.clone(),
        arguments: &start.arguments,
        directory,
        environment,
        removed: OTHER_TERMINALS_VARIABLES,
        recorded_name: None,
    };
    Ok((controller, spawn_in_pty(&launch, replica)?))
}

fn program(launch: &SessionLaunch, integration: Option<&IntegrationFiles>) -> ShellStart {
    let login_shell = login_shell(variable("SHELL", &launch.environment).as_deref());
    let shell = || {
        let shell = installed_shell(launch.shell.as_deref(), &login_shell);
        let zdotdir = variable("ZDOTDIR", &launch.environment);
        shell_start(shell, integration, zdotdir.as_deref())
    };
    match &launch.runs {
        SessionProgram::Shell => shell(),
        SessionProgram::Command(command) => ShellStart {
            program: command.program.clone(),
            argument_zero: command.program.clone().into_os_string(),
            arguments: command.arguments.clone(),
            environment: Vec::new(),
        },
        SessionProgram::TabCommand(words) if words.is_empty() => shell(),
        SessionProgram::TabCommand(words) => command_then_shell(words, &login_shell, &shell()),
        SessionProgram::ActionScript(script) => {
            let port = WorktreePlaceholder::Port.variable();
            let action = ActionTab {
                script,
                directory: &launch.directory,
                helper: integration.and_then(IntegrationFiles::helper),
                has_port: launch.environment.iter().any(|(name, _)| name == port),
            };
            action_then_shell(&action, &login_shell, &shell())
        }
    }
}

/// -1 reads as a failure. A wait that failed for any reason but a child
/// reaped elsewhere left it unreaped, so its group is still its own to signal.
fn recorded_exit(ended: io::Result<ProgramExit>) -> (ProgramExit, bool) {
    match ended {
        Ok(exit) => (exit, false),
        Err(error) => {
            let is_reaped_elsewhere =
                error.raw_os_error() == Some(rustix::io::Errno::CHILD.raw_os_error());
            (ProgramExit::Code(-1), !is_reaped_elsewhere)
        }
    }
}

/// Nothing waits on the program any longer, so the kill follows on a timer.
fn hang_up_then_kill(pid: i32) {
    hang_up_group(pid);
    tokio::spawn(async move {
        tokio::time::sleep(KILL_AFTER_HANG_UP).await;
        kill_group(pid);
    });
}

impl Drop for Session {
    /// The daemon going away ends its programs, as closing a window does.
    fn drop(&mut self) {
        if self.exit.is_none() {
            hang_up_group(self.program_group());
        }
    }
}

async fn next_batch(output: Option<&mut SessionOutput>) -> Option<Vec<u8>> {
    output?.next().await
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::fd::{BorrowedFd, OwnedFd};
    use std::sync::{Arc, Weak};

    use multishell_subprocess::inherited_variables::is_shell_state;
    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;
    use crate::sessions::session_output::tests::is_let_go;
    use crate::test_support::{launch_in, shell_script_in};
    use multishell_core::integrations::pane_variables;
    use multishell_core::shared::terminal::TerminalSize;

    #[test]
    fn a_wait_that_failed_with_the_child_unreaped_leaves_a_program_to_hang_up() {
        let failed = io::Error::other("no child signal handler");
        assert_eq!(recorded_exit(Err(failed)), (ProgramExit::Code(-1), true));
    }

    #[test]
    fn a_child_reaped_elsewhere_or_one_that_exited_has_no_program_left_to_hang_up() {
        let reaped = io::Error::from_raw_os_error(rustix::io::Errno::CHILD.raw_os_error());
        assert_eq!(recorded_exit(Err(reaped)), (ProgramExit::Code(-1), false));
        assert_eq!(
            recorded_exit(Ok(ProgramExit::Signal(9))),
            (ProgramExit::Signal(9), false)
        );
    }

    #[test]
    fn a_chosen_shell_is_started_and_a_tabs_command_runs_in_the_login_shell_before_it() {
        let scratch = scratch_dir("chosen-shell");
        let chosen = write_script("exit 0", &scratch.path().join("fish")).unwrap();
        let launch = |runs| launch_through(&chosen, runs);

        let plain = program(&launch(SessionProgram::Shell), None);
        let through = program(&launch(tab_command("claude")), None);

        assert_eq!(plain.program, chosen);
        assert_ne!(through.program, plain.program);
        let line = through.arguments.last().unwrap();
        let expected = format!("claude\nexec {}", chosen.display());
        assert!(line.starts_with(expected.as_str()), "{line}");
    }

    #[test]
    fn a_chosen_shell_that_is_no_longer_installed_gives_way_to_the_login_shell() {
        let gone = Path::new("/no/such/shell");
        let login_shell = login_shell(std::env::var_os("SHELL").as_deref());

        let plain = program(&launch_through(gone, SessionProgram::Shell), None);
        let through = program(&launch_through(gone, tab_command("claude")), None);

        assert_eq!(plain.program, login_shell);
        let line = through.arguments.last().unwrap();
        assert!(!line.contains("/no/such/shell"), "{line}");
    }

    const FLOOD: &str = "exec cat /dev/zero";

    fn started(script: &str) -> (Session, Weak<OwnedFd>) {
        let launch = shell_script_in(Path::new("/"), script);
        let mut session =
            Session::start(SessionId(1), &launch, true, SessionAccess::default()).unwrap();
        let controller = Arc::new(session.controller.as_fd().try_clone_to_owned().unwrap());
        let held = Arc::downgrade(&controller);
        session.output = Some(SessionOutput::start(controller).unwrap());
        (session, held)
    }

    #[tokio::test]
    async fn a_closed_session_leaves_no_thread_reading_its_output() {
        let local = tokio::task::LocalSet::new();
        for script in ["read line", FLOOD] {
            let controller = local
                .run_until(async {
                    let (session, controller) = started(script);
                    let (commands, received) = mpsc::unbounded_channel();
                    let running =
                        tokio::task::spawn_local(session.run(received, Registry::default()));
                    commands.send(SessionCommand::Close).ok().unwrap();
                    let ended = tokio::time::timeout(Duration::from_secs(10), running).await;
                    ended.unwrap().unwrap();
                    controller
                })
                .await;

            assert!(is_let_go(&controller).await, "{script}");
        }
    }

    #[tokio::test]
    async fn a_daemon_that_stops_leaves_no_thread_reading_its_sessions_output() {
        for script in ["read line", FLOOD] {
            let local = tokio::task::LocalSet::new();
            let (_commands, received) = mpsc::unbounded_channel();
            let controller = local
                .run_until(async {
                    let (session, controller) = started(script);
                    tokio::task::spawn_local(session.run(received, Registry::default()));
                    tokio::task::yield_now().await;
                    controller
                })
                .await;

            drop(local);

            assert!(is_let_go(&controller).await, "{script}");
        }
    }

    #[tokio::test]
    async fn a_job_that_goes_on_printing_after_the_program_ended_holds_the_end_up_no_longer() {
        let (mut session, _) = started("read line");
        let (controller, job) = pty::open(size()).unwrap();
        session.output = Some(SessionOutput::start(controller).unwrap());
        let printing = std::thread::spawn(move || {
            while matches!(rustix::io::write(&job, b"."), Ok(1..)) {
                std::thread::sleep(Duration::from_millis(20));
            }
        });

        let taken = session.take_last_output(OUTPUT_GRACE_AFTER_EXIT * 2);
        let ended = tokio::time::timeout(Duration::from_secs(5), taken).await;
        drop(session);

        assert!(ended.is_ok(), "the job held the session up");
        printing.join().unwrap();
    }

    struct OnceStalled {
        controller: OwnedFd,
        stall: Cell<Duration>,
    }

    impl AsFd for OnceStalled {
        fn as_fd(&self) -> BorrowedFd<'_> {
            std::thread::sleep(self.stall.take());
            self.controller.as_fd()
        }
    }

    #[tokio::test]
    async fn the_last_output_is_kept_though_its_thread_had_no_turn_for_longer_than_the_grace() {
        let (mut session, _) = started("read line");
        let (frames, mut sent) = mpsc::channel(8);
        session.subscribers.push(Subscriber {
            connection: ConnectionId::next(),
            frames,
        });
        let (controller, program) = pty::open(size()).unwrap();
        rustix::io::write(&program, b"last words").unwrap();
        let controller = OnceStalled {
            controller,
            stall: Cell::new(OUTPUT_GRACE_AFTER_EXIT * 2),
        };
        session.output = Some(SessionOutput::start(controller).unwrap());

        session.take_last_output(LONGEST_LAST_OUTPUT).await;

        let last = Frame::Output {
            session: session.id,
            bytes: b"last words".to_vec(),
        };
        assert_eq!(sent.try_recv().ok(), Some(last));
    }

    #[tokio::test]
    async fn answers_a_program_never_reads_stop_piling_up_and_keys_are_still_kept() {
        let (mut session, _) = started("read line");
        let questions = b"\x1b[c".repeat(16 * 1024);
        session.pass_on(questions.clone()).await;
        let one_batch = session.pending_input.len();
        assert!(one_batch > questions.len());

        for _ in 0..MOST_UNREAD_ANSWERS / one_batch * 4 {
            session.pass_on(questions.clone()).await;
        }

        let held = session.pending_input.len();
        assert!(held <= MOST_UNREAD_ANSWERS + one_batch, "{held} bytes held");
        session.queue_input(b"key".to_vec());
        assert_eq!(session.pending_input.len(), held + 3);
        session.note_input_taken(held + 3);
        session.pass_on(questions).await;
        assert_eq!(session.pending_input.len(), one_batch);
    }

    #[tokio::test]
    async fn return_sends_a_line_feed_too_while_the_program_has_linefeed_mode_on() {
        let (mut session, _) = started("read line");
        let mut queued = async |output: &[u8]| {
            session.pass_on(output.to_vec()).await;
            session.queue_input(b"ls\ra".to_vec());
            session.pending_input.drain(..).collect::<Vec<u8>>()
        };
        assert_eq!(queued(b"text").await, b"ls\ra");
        assert_eq!(queued(b"\x1b[20h").await, b"ls\r\na");
        assert_eq!(queued(b"\x1b[20l").await, b"ls\ra");
    }

    #[tokio::test]
    async fn a_program_that_hears_of_resizes_is_told_of_one_with_nothing_printed_after_it() {
        let (mut session, _) = started("read line");
        let mut told_after = async |output: &[u8]| {
            session.pass_on(output.to_vec()).await;
            session.pending_input.clear();
            let size = TerminalSize {
                columns: 30,
                rows: 10,
                cell_width: 8,
                cell_height: 16,
            };
            session.obey(SessionCommand::Resize(size)).await;
            session.pending_input.drain(..).collect::<Vec<u8>>()
        };
        assert_eq!(told_after(b"text").await, b"");
        assert_eq!(told_after(b"\x1b[?2048h").await, b"\x1b[48;10;30;160;240t");
        assert_eq!(told_after(b"\x1b[?2048l").await, b"");
    }

    fn name_told(integration: Option<&IntegrationFiles>, environment: &[(&str, &str)]) -> String {
        const ASKS_ITS_NAME: &[u8] = b"\x1bP+q544e\x1b\\";
        let mut launch = launch_in(Path::new("/"));
        let owned = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        launch.environment.extend(environment.iter().map(owned));
        let access = SessionAccess {
            integration,
            ..SessionAccess::default()
        };
        let mut session = Session::start(SessionId(1), &launch, true, access).unwrap();
        String::from_utf8(session.screen.write(ASKS_ITS_NAME)).unwrap()
    }

    #[tokio::test]
    async fn a_program_asking_the_terminals_name_is_told_the_term_its_session_was_given() {
        let answer = |name: &str| {
            let digits: String = name.bytes().map(|byte| format!("{byte:02X}")).collect();
            format!("\x1bP1+r544E={digits}\x1b\\")
        };
        let files = IntegrationFiles::write("", None).unwrap();
        assert_eq!(name_told(Some(&files), &[]), answer("xterm-ghostty"));
        assert_eq!(name_told(None, &[]), answer("xterm-256color"));
        let users = [("TERM", "xterm-kitty")];
        assert_eq!(name_told(Some(&files), &users), answer("xterm-kitty"));
    }

    #[test]
    fn no_variable_a_pane_is_given_is_handed_on_to_a_program_the_app_runs() {
        for name in pane_variables::all() {
            assert!(is_shell_state(name), "{name}");
        }
    }

    fn tab_command(word: &str) -> SessionProgram {
        SessionProgram::TabCommand(vec![word.to_owned()])
    }

    fn launch_through(shell: &Path, runs: SessionProgram) -> SessionLaunch {
        SessionLaunch {
            runs,
            shell: Some(shell.to_path_buf()),
            ..launch_in(Path::new("/"))
        }
    }

    fn size() -> TerminalSize {
        TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        }
    }
}
