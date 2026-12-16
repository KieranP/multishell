use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
use tokio::io::AsyncWriteExt;
use tokio::net::unix::pipe;
use tokio::sync::mpsc;

use super::history_compression::HistoryCompression;
use super::named_images::{NamedImages, OutputPiece};
use super::password_prompt::PasswordPrompt;
use super::screen::{ClipboardQuestion, FORM_FEED, RESET, Screen, ScreenEvent};
use super::session_output::SessionOutput;
use super::session_state::StateKeeper;
use super::state_wakes::{self, StateWakes};
use super::working_directory::{ReportedDirectory, reported_directory};
use super::{Registry, SessionCommand};
use crate::connection::ConnectionId;
use crate::control::wire_uuid;
use crate::executable::installed_shell;
use crate::process::{self, KILL_AFTER_HANG_UP, Launch};
use crate::process_log::log_error;
use crate::protocol::{
    ActionRun, Event, Frame, ReplyBody, ReplyMessage, RequestFailure, RequestId, SessionExit,
    SessionId, SessionLaunch, SessionSummary, StateNews,
};
use crate::pty;
use crate::shell_integration::{
    ActionTab, IntegrationFiles, ShellStart, action_then_shell, command_then_shell, shell_start,
};
use crate::work_recording::timing_state_report;

/// After the program exits, output its last writes left in the pty arrives
/// within this; past it, a background job holding the pty keeps it open.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);
/// What every host can look up, for a session without our terminfo.
const PLAIN_TERM: &str = "xterm-256color";
/// The engine is Ghostty's, and the integration's terminal half writes its
/// marks only where the terminal names itself so.
const TERM_PROGRAM: &str = "ghostty";
/// The pane a hook inside the session names when it reports.
const PANE_ID_VARIABLE: &str = "MULTISHELL_PANE_ID";
/// Where a hook inside the session reports.
const SOCKET_VARIABLE: &str = "MULTISHELL_SOCKET";
/// The process the session's shell is a child of, where the helper's walk up
/// from a prompt stops: the app, or a host's daemon.
const APP_PID_VARIABLE: &str = "MULTISHELL_APP_PID";
/// What the shell puts back in front of PATH once a login profile has moved
/// it; Docs/design/terminals/sessions.md.
const LEADING_PATH_VARIABLE: &str = "MULTISHELL_LEADING_PATH";

struct Subscriber {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
}

pub(super) struct Session {
    id: SessionId,
    pid: i32,
    /// Taken by `run`, which awaits its exit.
    child: Option<process::Child>,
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
    is_closing: bool,
    exit: Option<SessionExit>,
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
}

/// An action's run; its first end mark is its wrapper's, the shell after it
/// marking only its own commands.
#[derive(Clone, Copy)]
enum ActionProgress {
    Running { since: Instant },
    Ended,
}

impl ActionProgress {
    fn at(self, now: Instant) -> ActionRun {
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
        socket: Option<&Path>,
        integration: Option<&IntegrationFiles>,
        helper_folder: Option<&Path>,
    ) -> io::Result<Session> {
        let (controller, replica) = pty::open(launch.size)?;
        let mut screen = Screen::new(launch.size).map_err(io::Error::other)?;
        if let Some(colors) = &launch.colors {
            screen.set_colors(colors).map_err(io::Error::other)?;
        }
        screen.set_rules(&launch.rules).map_err(io::Error::other)?;
        let mut named_images = NamedImages::default();
        named_images.set_rules(&launch.rules);
        let start = program(launch, integration);
        let mut environment = vec![
            ("TERM".to_owned(), PLAIN_TERM.to_owned()),
            ("COLORTERM".to_owned(), "truecolor".to_owned()),
            ("TERM_PROGRAM".to_owned(), TERM_PROGRAM.to_owned()),
            (PANE_ID_VARIABLE.to_owned(), wire_uuid::text(launch.pane)),
            (APP_PID_VARIABLE.to_owned(), std::process::id().to_string()),
        ];
        if let Some(socket) = socket {
            environment.push((SOCKET_VARIABLE.to_owned(), socket.display().to_string()));
        }
        if let Some(files) = integration {
            environment.extend(files.terminal_environment());
        }
        environment.extend(launch.environment.iter().cloned());
        if let Some(folder) = helper_folder {
            let folder = folder.display().to_string();
            let inherited = variable("PATH", &launch.environment);
            let inherited = inherited.as_deref().map(OsStr::to_string_lossy);
            let path = search_path(&folder, inherited.as_deref());
            environment.push(("PATH".to_owned(), path));
            environment.push((LEADING_PATH_VARIABLE.to_owned(), folder));
        }
        // Last, so a ZDOTDIR the client set is handed on, not used.
        environment.extend(start.environment);
        let (program, argument_zero, arguments) =
            (start.program, start.argument_zero, start.arguments);
        // As Ghostty does: a tab outlives its folder's drive being unmounted.
        let directory = if launch.directory.is_dir() {
            &launch.directory
        } else {
            Path::new(".")
        };
        let output = SessionOutput::start(controller.try_clone()?)?;
        let controller = pipe::Sender::from_owned_fd_unchecked(controller)?;
        let child = process::spawn_in_pty(
            &Launch {
                program: &program,
                argument_zero,
                arguments: &arguments,
                directory,
                environment: &environment,
                removed: &[],
            },
            replica,
        )?;
        Ok(Session {
            id,
            pid: child.pid,
            child: Some(child),
            controller,
            output: Some(output),
            screen,
            named_images,
            history_compression: HistoryCompression::default(),
            subscribers: Vec::new(),
            pending_input: VecDeque::new(),
            is_closing: false,
            exit: None,
            keeper: StateKeeper::new(launch.agent.clone()),
            wakes: StateWakes::default(),
            summary: SessionSummary::default(),
            action: launch
                .action_script
                .as_ref()
                .map(|_| ActionProgress::Running {
                    since: Instant::now(),
                }),
            told_agent_directory: None,
            password_prompt: PasswordPrompt::default(),
            seen_by: Vec::new(),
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
                Some(child) => process::wait_for_exit(child).await,
                None => Err(io::Error::other("the session's program was taken")),
            }
        });
        let mut kill_deadline: Option<Pin<Box<tokio::time::Sleep>>> = None;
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
                        Ok(count) => { self.pending_input.drain(..count); }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => self.pending_input.clear(),
                    }
                }
                // Once closing, nothing a client sends matters to the session.
                command = commands.recv(), if !self.is_closing => match command {
                    Some(SessionCommand::Close) | None => {
                        self.close();
                        kill_deadline = Some(Box::pin(tokio::time::sleep(KILL_AFTER_HANG_UP)));
                    }
                    Some(command) => self.obey(command).await,
                },
                () = until(kill_deadline.as_mut()), if kill_deadline.is_some() => {
                    process::kill(self.pid);
                    kill_deadline = None;
                }
                () = state_wakes::sleep_until(self.wakes.next()) => self.wake().await,
                () = state_wakes::sleep_until(self.password_prompt.next_check()) => {
                    self.check_password_prompt().await;
                }
                () = state_wakes::sleep_until(self.history_compression.next_step()) => {
                    let has_more = self.screen.compress_some_history();
                    self.history_compression.plan_after_step(has_more, Instant::now());
                }
                ended = &mut exit => break ended.unwrap_or_else(|error| Err(error.into())),
            }
        };
        let (exit, may_still_run) = recorded_exit(ended);
        if may_still_run {
            hang_up_then_kill(self.pid);
        }
        // Set before the drain, so a drop during it signals no reaped pid's group.
        self.exit = Some(exit);
        self.password_prompt.end();
        self.take_last_output().await;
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

    fn exit_event(&self, exit: SessionExit) -> Frame {
        Frame::Event(Event::SessionExited {
            session: self.id,
            exit,
        })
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
                self.set_seen(connection, false).await;
            }
            SessionCommand::SetSeen {
                connection,
                is_seen,
            } => self.set_seen(connection, is_seen).await,
            SessionCommand::SetColors(colors) => {
                let report = self.screen.set_colors(&colors).unwrap_or_default();
                self.queue_input(report);
            }
            SessionCommand::SetRules(rules) => {
                let _unchanged = self.screen.set_rules(&rules);
                self.named_images.set_rules(&rules);
            }
            SessionCommand::ClearState => {
                self.change_state(|keeper, now| {
                    keeper.clear(now);
                    Vec::new()
                })
                .await;
            }
            // A session no longer live takes no reports, as Swift's dropped
            // a report for a pane whose shell had gone.
            SessionCommand::Report(report) => {
                if self.exit.is_none() {
                    timing_state_report(self.change_state(|keeper, now| {
                        keeper.take_report(&report, now, |pid| !process::is_taken(pid))
                    }))
                    .await;
                }
            }
            SessionCommand::ReadMemory(answer) => {
                if let Some(memory) = self.screen.memory() {
                    let _asker_gone = answer.send(memory);
                }
            }
            SessionCommand::Input(bytes) => self.queue_input(bytes),
            SessionCommand::Resize(size) => {
                let _unchanged = self.screen.resize(size);
                self.history_compression.plan_after_output(Instant::now());
                if self.exit.is_none() {
                    let _unchanged = pty::resize(self.controller.as_fd(), size);
                }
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
            result: Ok(ReplyBody::Attached {
                size: self.screen.size(),
            }),
        });
        let snapshot = Frame::Snapshot {
            session: self.id,
            bytes: self.screen.snapshot().unwrap_or_else(|error| {
                log_error("taking a terminal's snapshot", &error);
                Vec::new()
            }),
        };
        let summary = self.changed_event(Instant::now());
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
        self.queue_input(answers);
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
        let now = Instant::now();
        let before = self.summary_at(now);
        let mut news = Vec::new();
        for event in events {
            news.extend(self.note(event, now));
        }
        self.publish(before, news, now).await;
    }

    fn queue_input(&mut self, bytes: Vec<u8>) {
        if !self.is_closing && self.exit.is_none() {
            self.pending_input.extend(bytes);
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
            self.queue_input(question.refusal);
        }
    }

    async fn check_password_prompt(&mut self) {
        if self.password_prompt.check(&self.controller, Instant::now()) {
            self.broadcast(self.password_prompt_event()).await;
        }
    }

    fn note(&mut self, event: ScreenEvent, now: Instant) -> Option<StateNews> {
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

    /// The poll for gone processes, or the sweep of failed workers, is due.
    async fn wake(&mut self) {
        let due = self.wakes.take_due(Instant::now());
        self.change_state(|keeper, now| {
            let mut news = Vec::new();
            if due.polls {
                news = keeper.sweep_gone_pids(now, |pid| !process::is_taken(pid));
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
        change: impl FnOnce(&mut StateKeeper, Instant) -> Vec<StateNews>,
    ) {
        let now = Instant::now();
        let before = self.summary_at(now);
        let news = change(&mut self.keeper, now);
        self.publish(before, news, now).await;
    }

    /// Tells the subscribers where the summary moved, then what was news,
    /// and sets when the state next wants looking at.
    async fn publish(&mut self, before: SessionSummary, news: Vec<StateNews>, now: Instant) {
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
    fn summary_at(&self, now: Instant) -> SessionSummary {
        let mut summary = self.summary.clone();
        self.keeper.fill(&mut summary, now);
        summary.action_run = self.action.map(|action| action.at(now));
        summary
    }

    fn changed_event(&self, now: Instant) -> Frame {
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

    /// Until the pty reports its other side closed, or goes quiet.
    async fn take_last_output(&mut self) {
        while let Ok(Some(batch)) =
            tokio::time::timeout(OUTPUT_GRACE_AFTER_EXIT, next_batch(self.output.as_mut())).await
        {
            self.take_output(batch).await;
        }
        self.output = None;
    }

    fn close(&mut self) {
        if !self.is_closing {
            self.is_closing = true;
            self.pending_input.clear();
            if self.exit.is_none() {
                process::hang_up(self.pid);
            }
        }
    }
}

/// As the client gave it to the session, else as the daemon has it.
fn variable(name: &str, given: &[(String, String)]) -> Option<OsString> {
    let given = given.iter().rev().find(|(key, _)| key == name);
    given
        .map(|(_, value)| OsString::from(value))
        .or_else(|| std::env::var_os(name))
}

/// The helper's folder leads, so another build's on the PATH never answers.
fn search_path(helper_folder: &str, inherited: Option<&str>) -> String {
    let others = inherited
        .unwrap_or_default()
        .split(':')
        .filter(|entry| !entry.is_empty() && *entry != helper_folder);
    std::iter::once(helper_folder)
        .chain(others)
        .collect::<Vec<_>>()
        .join(":")
}

/// The command asked for, else the shell with its integration.
fn program(launch: &SessionLaunch, integration: Option<&IntegrationFiles>) -> ShellStart {
    if let Some(command) = &launch.command {
        return ShellStart {
            program: command.program.clone(),
            argument_zero: command.program.clone().into_os_string(),
            arguments: command.arguments.clone(),
            environment: Vec::new(),
        };
    }
    let login_shell = process::login_shell(variable("SHELL", &launch.environment).as_deref());
    let shell = installed_shell(launch.shell.as_deref(), &login_shell);
    let zdotdir = variable("ZDOTDIR", &launch.environment);
    let start = shell_start(shell, integration, zdotdir.as_deref());
    if let Some(script) = &launch.action_script {
        let port = WorktreePlaceholder::Port.variable();
        let action = ActionTab {
            script,
            directory: &launch.directory,
            helper: integration.and_then(IntegrationFiles::helper),
            has_port: launch.environment.iter().any(|(name, _)| name == port),
        };
        return action_then_shell(&action, &login_shell, &start);
    }
    match &launch.tab_command {
        Some(words) if !words.is_empty() => command_then_shell(words, &login_shell, &start),
        _ => start,
    }
}

/// -1 reads as a failure. A wait that failed for any reason but a child
/// reaped elsewhere left it unreaped, so its group is still its own to signal.
fn recorded_exit(ended: io::Result<SessionExit>) -> (SessionExit, bool) {
    match ended {
        Ok(exit) => (exit, false),
        Err(error) => {
            let is_reaped_elsewhere =
                error.raw_os_error() == Some(rustix::io::Errno::CHILD.raw_os_error());
            (SessionExit::Code(-1), !is_reaped_elsewhere)
        }
    }
}

/// Nothing waits on the program any longer, so the kill follows on a timer.
fn hang_up_then_kill(pid: i32) {
    process::hang_up(pid);
    tokio::spawn(async move {
        tokio::time::sleep(KILL_AFTER_HANG_UP).await;
        process::kill(pid);
    });
}

impl Drop for Session {
    /// The daemon going away ends its programs, as closing a window does.
    fn drop(&mut self) {
        if self.exit.is_none() {
            process::hang_up(self.pid);
        }
    }
}

async fn next_batch(output: Option<&mut SessionOutput>) -> Option<Vec<u8>> {
    output?.next().await
}

/// Resolves when the deadline does; never, where there is none.
async fn until(deadline: Option<&mut Pin<Box<tokio::time::Sleep>>>) {
    match deadline {
        Some(deadline) => deadline.await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::OwnedFd;
    use std::path::PathBuf;
    use std::sync::{Arc, Weak};

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;
    use crate::protocol::{LaunchCommand, TerminalRules};
    use crate::sessions::session_output::tests::is_let_go;

    #[test]
    fn the_helpers_folder_leads_the_path_once_ahead_of_another_builds() {
        assert_eq!(
            search_path(
                "/build/bin",
                Some("/usr/bin:/installed/bin:/build/bin::/bin")
            ),
            "/build/bin:/usr/bin:/installed/bin:/bin"
        );
        assert_eq!(search_path("/build/bin", None), "/build/bin");
    }

    #[test]
    fn a_wait_that_failed_with_the_child_unreaped_leaves_a_program_to_hang_up() {
        let failed = io::Error::other("no child signal handler");
        assert_eq!(recorded_exit(Err(failed)), (SessionExit::Code(-1), true));
    }

    #[test]
    fn a_child_reaped_elsewhere_or_one_that_exited_has_no_program_left_to_hang_up() {
        let reaped = io::Error::from_raw_os_error(rustix::io::Errno::CHILD.raw_os_error());
        assert_eq!(recorded_exit(Err(reaped)), (SessionExit::Code(-1), false));
        assert_eq!(
            recorded_exit(Ok(SessionExit::Signal(9))),
            (SessionExit::Signal(9), false)
        );
    }

    #[test]
    fn a_chosen_shell_is_started_and_a_tabs_command_runs_in_the_login_shell_before_it() {
        let scratch = scratch_dir("chosen-shell");
        let chosen = write_script("exit 0", &scratch.path().join("fish")).unwrap();
        let launch = |tab_command| launch_in(&chosen, tab_command);

        let plain = program(&launch(None), None);
        let through = program(&launch(Some(vec!["claude".to_owned()])), None);

        assert_eq!(plain.program, chosen);
        assert_ne!(through.program, plain.program);
        let line = through.arguments.last().unwrap();
        let expected = format!("claude\nexec {}", chosen.display());
        assert!(line.starts_with(expected.as_str()), "{line}");
    }

    #[test]
    fn a_chosen_shell_that_is_no_longer_installed_gives_way_to_the_login_shell() {
        let gone = Path::new("/no/such/shell");
        let login_shell = process::login_shell(std::env::var_os("SHELL").as_deref());

        let plain = program(&launch_in(gone, None), None);
        let through = program(&launch_in(gone, Some(vec!["claude".to_owned()])), None);

        assert_eq!(plain.program, login_shell);
        let line = through.arguments.last().unwrap();
        assert!(!line.contains("/no/such/shell"), "{line}");
    }

    const FLOOD: &str = "exec cat /dev/zero";

    fn started(script: &str) -> (Session, Weak<OwnedFd>) {
        let mut launch = launch_in(Path::new("/bin/sh"), None);
        launch.command = Some(LaunchCommand {
            program: "/bin/sh".into(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
        });
        let mut session = Session::start(SessionId(1), &launch, None, None, None).unwrap();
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

    fn launch_in(shell: &Path, tab_command: Option<Vec<String>>) -> SessionLaunch {
        SessionLaunch {
            pane: uuid::Uuid::new_v4(),
            command: None,
            tab_command,
            action_script: None,
            shell: Some(shell.to_path_buf()),
            directory: PathBuf::from("/"),
            size: crate::protocol::TerminalSize {
                columns: 80,
                rows: 24,
                cell_width: 8,
                cell_height: 16,
            },
            environment: Vec::new(),
            agent: None,
            colors: None,
            rules: TerminalRules::default(),
        }
    }
}
