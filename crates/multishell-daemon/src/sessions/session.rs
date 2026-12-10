use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::pin::Pin;
use std::sync::PoisonError;
use std::time::Duration;

use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::sync::mpsc;

use super::screen::Screen;
use super::{Registry, SessionCommand};
use crate::connection::ConnectionId;
use crate::process::{self, Launch};
use crate::protocol::{
    Event, Frame, ReplyBody, ReplyMessage, RequestFailure, RequestId, SessionExit, SessionId,
    SessionLaunch,
};
use crate::pty::{self, Pty};

/// One read of the pty; larger than a burst's chunk, small enough to stream.
const READ_CHUNK: usize = 64 * 1024;
/// After the program exits, output its last writes left in the pty arrives
/// within this; past it, a background job holding the pty keeps it open.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);
/// A program that ignores its hang-up is killed after this.
const KILL_AFTER_HANG_UP: Duration = Duration::from_secs(3);
const TERM: &str = "xterm-256color";

type ExitFuture = Pin<Box<dyn Future<Output = io::Result<SessionExit>>>>;

struct Subscriber {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
}

pub(super) struct Session {
    id: SessionId,
    pid: i32,
    controller: AsyncFd<OwnedFd>,
    screen: Screen,
    subscribers: Vec<Subscriber>,
    /// Keys, pastes and the screen's answers not yet taken by the pty.
    pending_input: Vec<u8>,
    is_closing: bool,
    /// Every holder of the pty's other side has closed it.
    is_pty_closed: bool,
    exit: Option<SessionExit>,
}

impl Session {
    /// Spawns the program in a new pty; the session runs once `run` is awaited.
    pub(super) fn start(id: SessionId, launch: &SessionLaunch) -> io::Result<Session> {
        let pty = Pty::open(launch.size)?;
        let screen = Screen::new(launch.size).map_err(io::Error::other)?;
        let mut environment = vec![
            ("TERM".to_owned(), TERM.to_owned()),
            ("COLORTERM".to_owned(), "truecolor".to_owned()),
        ];
        environment.extend(launch.environment.iter().cloned());
        let (program, argument_zero, arguments) = match &launch.command {
            Some(command) => (
                command.program.clone(),
                command.program.clone().into_os_string(),
                command.arguments.clone(),
            ),
            None => {
                let shell = process::login_shell(std::env::var_os("SHELL").as_deref());
                let argument_zero = process::login_argument_zero(&shell);
                (shell, argument_zero, Vec::new())
            }
        };
        let pid = process::spawn_in_pty(
            &Launch {
                program: &program,
                argument_zero,
                arguments: &arguments,
                directory: &launch.directory,
                environment: &environment,
            },
            pty.replica_path(),
        )?;
        // SAFETY: the AsyncFd owns the controller, so it stays open while registered.
        let controller = unsafe { AsyncFd::register(pty.into_controller()) }?;
        Ok(Session {
            id,
            pid,
            controller,
            screen,
            subscribers: Vec::new(),
            pending_input: Vec::new(),
            is_closing: false,
            is_pty_closed: false,
            exit: None,
        })
    }

    /// Runs until the program exits and the session is closed. An exited
    /// session stays to be attached to, so an exit before the attach is seen.
    pub(super) async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<SessionCommand>,
        registry: Registry,
    ) {
        let mut exit: ExitFuture = Box::pin(process::wait_for_exit(self.pid));
        let mut kill_deadline: Option<Pin<Box<tokio::time::Sleep>>> = None;
        let mut buffer = vec![0; READ_CHUNK];
        let ended = loop {
            let wants_to_write = !self.pending_input.is_empty();
            tokio::select! {
                ready = self.controller.ready(Interest::READABLE), if !self.is_pty_closed => {
                    if let Ok(mut guard) = ready {
                        match guard.try_io(|fd| read_into(fd.get_ref(), &mut buffer)) {
                            Ok(Ok(Some(count))) => self.take_output(&buffer[..count]).await,
                            Ok(_) => self.is_pty_closed = true,
                            Err(_would_block) => {}
                        }
                    }
                }
                ready = self.controller.ready(Interest::WRITABLE), if wants_to_write => {
                    if let Ok(mut guard) = ready {
                        let written = guard.try_io(|fd| {
                            rustix::io::write(fd.get_ref(), &self.pending_input).map_err(io::Error::from)
                        });
                        match written {
                            Ok(Ok(count)) => { self.pending_input.drain(..count); }
                            Ok(Err(_)) => self.pending_input.clear(),
                            Err(_would_block) => {}
                        }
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
                () = async { kill_deadline.as_mut().expect("guarded").await }, if kill_deadline.is_some() => {
                    process::kill(self.pid);
                    kill_deadline = None;
                }
                ended = &mut exit => break ended,
            }
        };
        self.take_last_output(&mut buffer).await;
        // Only another reaper could have taken the status; -1 reads as a failure.
        let exit = ended.unwrap_or(SessionExit::Code(-1));
        self.exit = Some(exit);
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
            SessionCommand::Detach { connection } => self
                .subscribers
                .retain(|subscriber| subscriber.connection != connection),
            SessionCommand::Input(bytes) => {
                if !self.is_closing && self.exit.is_none() {
                    self.pending_input.extend_from_slice(&bytes);
                }
            }
            SessionCommand::Resize(size) => {
                let _unchanged = self.screen.resize(size);
                if self.exit.is_none() {
                    let _unchanged = pty::resize(self.controller.get_ref().as_fd(), size);
                }
            }
            SessionCommand::Close => self.close(),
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
            bytes: self.screen.snapshot().unwrap_or_default(),
        };
        if frames.send(reply).await.is_err() || frames.send(snapshot).await.is_err() {
            return;
        }
        if let Some(exit) = self.exit {
            let _gone = frames.send(self.exit_event(exit)).await;
            return;
        }
        self.subscribers
            .retain(|subscriber| subscriber.connection != connection);
        self.subscribers.push(Subscriber { connection, frames });
    }

    async fn take_output(&mut self, bytes: &[u8]) {
        let answers = self.screen.write(bytes);
        if !self.is_closing {
            self.pending_input.extend_from_slice(&answers);
        }
        let mut gone = Vec::new();
        for (index, subscriber) in self.subscribers.iter().enumerate() {
            let frame = Frame::Output {
                session: self.id,
                bytes: bytes.to_vec(),
            };
            if subscriber.frames.send(frame).await.is_err() {
                gone.push(index);
            }
        }
        for index in gone.into_iter().rev() {
            self.subscribers.remove(index);
        }
    }

    /// Reads until the pty reports its other side closed, or goes quiet.
    async fn take_last_output(&mut self, buffer: &mut [u8]) {
        while !self.is_pty_closed {
            let ready = tokio::time::timeout(
                OUTPUT_GRACE_AFTER_EXIT,
                self.controller.ready(Interest::READABLE),
            )
            .await;
            let Ok(Ok(mut guard)) = ready else {
                return;
            };
            match guard.try_io(|fd| read_into(fd.get_ref(), buffer)) {
                Ok(Ok(Some(count))) => {
                    let bytes = buffer[..count].to_vec();
                    self.take_output(&bytes).await;
                }
                Ok(_) => self.is_pty_closed = true,
                Err(_would_block) => {}
            }
        }
    }

    fn close(&mut self) {
        if !self.is_closing {
            self.is_closing = true;
            self.pending_input.clear();
            self.subscribers.clear();
            if self.exit.is_none() {
                process::hang_up(self.pid);
            }
        }
    }
}

impl Drop for Session {
    /// The daemon going away ends its programs, as closing a window does.
    fn drop(&mut self) {
        if self.exit.is_none() {
            process::hang_up(self.pid);
        }
    }
}

/// `None` once the other side has closed: Linux reads EIO, macOS reads nothing.
fn read_into(fd: &OwnedFd, buffer: &mut [u8]) -> io::Result<Option<usize>> {
    match rustix::io::read(fd, buffer) {
        Ok(0) => Ok(None),
        Ok(count) => Ok(Some(count)),
        Err(rustix::io::Errno::IO) => Ok(None),
        Err(error) => Err(error.into()),
    }
}
