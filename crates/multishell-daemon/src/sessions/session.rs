use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use multishell_core::process_log::{log_error, log_program_report};
use multishell_core::shared::continuous_instant::ContinuousInstant;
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
use super::pending_input::PendingInput;
use super::program_start::{hang_up_then_kill, program, recorded_exit, spawn};
use super::screen::{ClipboardQuestion, RESET, Screen, ScreenEvent};
use super::session_clients::SessionClients;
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
    ActionRun, Event, Frame, RequestFailure, RequestId, SessionId, SessionLaunch, SessionProgram,
    SessionSummary, StateNews,
};
use crate::pty;
use crate::shell_integration::ShellStart;
use crate::timed_wait::KeptTimer;
use crate::work_recording::timing_state_report;

/// What the ended program left in the pty comes with no pause longer than this; past it, a
/// background job holding the pty keeps it open.
const LONGEST_QUIET_AFTER_EXIT: Duration = Duration::from_millis(250);
/// All of the last output, for a job that never goes quiet. The ended program left at most
/// a few batches, which a slow link still takes in this.
const LONGEST_LAST_OUTPUT: Duration = Duration::from_secs(5);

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
    clients: SessionClients,
    pending_input: PendingInput,
    is_closing: bool,
    exit: Option<ProgramExit>,
    keeper: StateKeeper,
    wakes: StateWakes,
    /// The title and directory; the keeper fills in the rest as it is sent.
    summary: SessionSummary,
    action: Option<ActionProgress>,
    /// Where the clients were last told the agent at the prompt runs.
    told_agent_directory: Option<PathBuf>,
    password_prompt: PasswordPrompt,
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
        can_enter_directory: bool,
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
        let directory = can_enter_directory.then_some(launch.directory.as_path());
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
            clients: SessionClients::default(),
            pending_input: PendingInput::default(),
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
                written = self.controller.write(self.pending_input.next_piece()),
                    if wants_to_write =>
                {
                    match written {
                        Ok(count) => self.pending_input.note_taken(count),
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => self.pending_input.clear(),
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
        registry.note_exited(self.id);
        // Told even while closing, as another app may still show it.
        let exited = self.exit_event(exit);
        self.clients.broadcast(exited).await;
        while !self.is_closing {
            match commands.recv().await {
                Some(SessionCommand::Close) | None => self.is_closing = true,
                Some(command) => self.obey(command).await,
            }
        }
        registry.remove(self.id);
        // An attach sent while the session closed still gets its answer.
        while let Ok(command) = commands.try_recv() {
            if let SessionCommand::Attach {
                request, frames, ..
            } = command
            {
                let refusal = Frame::reply(request, Err(RequestFailure::NoSuchSession(self.id)));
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
                self.clients.forget(connection);
                self.follow_visible();
                self.follow_seen().await;
            }
            SessionCommand::SetSeen {
                connection,
                is_seen,
            } => {
                self.clients.set_seen(connection, is_seen);
                self.follow_seen().await;
            }
            SessionCommand::SetVisible {
                connection,
                is_visible,
            } => {
                self.clients.set_visible(connection, is_visible);
                self.follow_visible();
            }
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
        if clearing.asks_for_prompt && self.takes_input() {
            self.pending_input.queue_form_feed();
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
        let reply = Frame::reply(request, Ok(Attach::reply(self.screen.size())));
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
        self.clients.subscribe(connection, frames);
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

    fn queue_answers(&mut self, answers: Vec<u8>) {
        if self.takes_input() {
            let adds_line_feeds = self.screen.has_linefeed_mode();
            self.pending_input.queue_answers(answers, adds_line_feeds);
        }
    }

    fn queue_input(&mut self, bytes: Vec<u8>) {
        if self.takes_input() {
            let adds_line_feeds = self.screen.has_linefeed_mode();
            self.pending_input.queue(bytes, adds_line_feeds);
        }
    }

    fn takes_input(&self) -> bool {
        !self.is_closing && self.exit.is_none()
    }

    async fn ask_for_clipboard(&mut self, question: ClipboardQuestion) {
        let asked = Frame::Event(Event::ClipboardRequested {
            session: self.id,
            request: question.request,
        });
        if !self.clients.ask_one(asked).await {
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

    async fn follow_seen(&mut self) {
        let is_seen = self.clients.are_looking();
        if self.exit.is_none() {
            self.password_prompt.follow_seen(is_seen, Instant::now());
        }
        self.change_state(|keeper, now| {
            keeper.set_seen(is_seen, now);
            Vec::new()
        })
        .await;
    }

    fn follow_visible(&mut self) {
        let is_visible = self.clients.show_it();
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

    /// Tells the clients where the summary moved, then what was news,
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

    /// None once closing, so a client's full channel never holds up the kill.
    async fn broadcast(&mut self, frame: Frame) {
        if !self.is_closing {
            self.clients.broadcast(frame).await;
        }
    }

    /// Until the pty reports its other side closed, goes quiet or has had `longest`.
    async fn take_last_output(&mut self, longest: Duration) {
        let started = Instant::now();
        while started.elapsed() < longest
            && let Some(output) = &mut self.output
        {
            match tokio::time::timeout(LONGEST_QUIET_AFTER_EXIT, output.next()).await {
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

    use super::*;
    use crate::sessions::session_output::tests::is_let_go;
    use crate::shell_integration::IntegrationFiles;
    use crate::test_support::{launch_in, shell_script_in, terminal_size};
    use multishell_core::integrations::pane_variables;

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
        let (controller, job) = pty::open(terminal_size(80, 24)).unwrap();
        session.output = Some(SessionOutput::start(controller).unwrap());
        let printing = std::thread::spawn(move || {
            while matches!(rustix::io::write(&job, b"."), Ok(1..)) {
                std::thread::sleep(Duration::from_millis(20));
            }
        });

        let taken = session.take_last_output(LONGEST_QUIET_AFTER_EXIT * 2);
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
        session.clients.subscribe(ConnectionId::next(), frames);
        let (controller, program) = pty::open(terminal_size(80, 24)).unwrap();
        rustix::io::write(&program, b"last words").unwrap();
        let controller = OnceStalled {
            controller,
            stall: Cell::new(LONGEST_QUIET_AFTER_EXIT * 2),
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
    async fn return_sends_a_line_feed_too_while_the_program_has_linefeed_mode_on() {
        let (mut session, _) = started("read line");
        let mut queued = async |output: &[u8]| {
            session.pass_on(output.to_vec()).await;
            session.queue_input(b"ls\ra".to_vec());
            taken_from(&mut session)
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
            let size = terminal_size(30, 10);
            session.obey(SessionCommand::Resize(size)).await;
            taken_from(&mut session)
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

    fn taken_from(session: &mut Session) -> Vec<u8> {
        let mut taken = Vec::new();
        while !session.pending_input.is_empty() {
            let piece = session.pending_input.next_piece().to_vec();
            session.pending_input.note_taken(piece.len());
            taken.extend(piece);
        }
        taken
    }
}
