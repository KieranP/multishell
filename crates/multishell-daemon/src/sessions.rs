//! Every terminal session on this host. libghostty's terminal is not `Send`,
//! so each session is a task on one thread of their own, reached by channels.

mod agent_states;
mod screen;
mod session;
mod session_state;
mod state_wakes;
mod working_directory;
mod worktree_states;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{mpsc, oneshot};
use tokio::task::LocalSet;
use uuid::Uuid;

use crate::connection::ConnectionId;
use crate::control::SessionStateReport;
use crate::git_watch::GitWatchOrder;
use crate::protocol::{Frame, RequestFailure, RequestId, SessionId, SessionLaunch, TerminalSize};
use crate::shell_integration::IntegrationFiles;
use session::Session;
use worktree_states::{WatchedFolder, WorktreeMessage, WorktreeStates};

/// What a connection asks of a running session.
pub(crate) enum SessionCommand {
    /// Answers the request, sends a snapshot, then streams output to `frames`.
    Attach {
        connection: ConnectionId,
        request: RequestId,
        frames: mpsc::Sender<Frame>,
    },
    Detach {
        connection: ConnectionId,
    },
    Input(Vec<u8>),
    Resize(TerminalSize),
    SetSeen {
        connection: ConnectionId,
        is_seen: bool,
    },
    ClearState,
    /// What a hook or the shell's integration reported over the helper's socket.
    Report(Box<SessionStateReport>),
    Close,
}

/// A running session's commands, and the pane its reports name.
struct Registered {
    pane: Uuid,
    commands: mpsc::UnboundedSender<SessionCommand>,
    /// Its program has ended; the session stays until closed, to be attached to.
    has_exited: bool,
}

type Registry = Arc<Mutex<HashMap<SessionId, Registered>>>;

struct OpenRequest {
    session: SessionId,
    launch: SessionLaunch,
    /// The helper's socket the session's hooks report to, where one is served.
    socket: Option<PathBuf>,
    reply: oneshot::Sender<Result<(), RequestFailure>>,
}

/// What the sessions' thread is asked.
enum ThreadMessage {
    Open(Box<OpenRequest>),
    /// Hangs up every session and removes the integration's files.
    ShutDown(oneshot::Sender<()>),
}

/// A handle on the sessions' thread; clones share it, and it ends with the last.
#[derive(Clone)]
pub(crate) struct Sessions {
    messages: mpsc::UnboundedSender<ThreadMessage>,
    /// The states reports naming only a directory leave on a worktree.
    worktrees: mpsc::UnboundedSender<WorktreeMessage>,
    registry: Registry,
    next_session: Arc<AtomicU64>,
}

impl Sessions {
    /// `helper` is the `multishell` a shell's integration falls back to
    /// where it cannot write to the socket itself; `integration_folder` as
    /// `DaemonSetup` says.
    pub(crate) fn start(
        helper: Option<&Path>,
        integration_folder: Option<&Path>,
    ) -> io::Result<Sessions> {
        let (messages, received) = mpsc::unbounded_channel();
        let (worktrees, worktree_messages) = mpsc::unbounded_channel();
        let registry = Registry::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let thread_registry = registry.clone();
        // Without them a shell still starts, plain, as one with no integration would.
        let helper = helper.map(|path| path.display().to_string());
        let integration =
            IntegrationFiles::write(helper.as_deref().unwrap_or_default(), integration_folder)
                .inspect_err(|error| {
                    eprintln!("multishell: writing the shell integration failed: {error}");
                })
                .ok();
        std::thread::Builder::new()
            .name("multishell-sessions".to_owned())
            .spawn(move || {
                let local = LocalSet::new();
                local.spawn_local(WorktreeStates::default().run(worktree_messages));
                local.block_on(
                    &runtime,
                    run_sessions(received, thread_registry, integration),
                );
            })?;
        Ok(Sessions {
            messages,
            worktrees,
            registry,
            next_session: Arc::new(AtomicU64::new(1)),
        })
    }

    pub(crate) async fn open(
        &self,
        launch: SessionLaunch,
        socket: Option<PathBuf>,
    ) -> Result<SessionId, RequestFailure> {
        if let Some(running) = self.reopened(launch.pane) {
            return Ok(running);
        }
        let session = SessionId(self.next_session.fetch_add(1, Ordering::Relaxed));
        let (reply, opened) = oneshot::channel();
        self.messages
            .send(ThreadMessage::Open(Box::new(OpenRequest {
                session,
                launch,
                socket,
                reply,
            })))
            .map_err(|_| RequestFailure::ShuttingDown)?;
        opened.await.map_err(|_| RequestFailure::ShuttingDown)??;
        Ok(session)
    }

    /// The pane's session where its program still runs, as after the app
    /// relaunched; one that has ended is closed, so the pane starts afresh
    /// and its reports reach the new one.
    fn reopened(&self, pane: Uuid) -> Option<SessionId> {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        let (session, registered) = registry.iter().find(|(_, it)| it.pane == pane)?;
        if !registered.has_exited {
            return Some(*session);
        }
        let _closed_already = registered.commands.send(SessionCommand::Close);
        None
    }

    pub(crate) fn send(
        &self,
        session: SessionId,
        command: SessionCommand,
    ) -> Result<(), RequestFailure> {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        registry
            .get(&session)
            .and_then(|registered| registered.commands.send(command).ok())
            .ok_or(RequestFailure::NoSuchSession(session))
    }

    /// To the session of the pane the report names. One naming a pane not
    /// running here is dropped, never matched by directory: any process may
    /// write a line. One naming only a directory marks the worktree holding it.
    pub(crate) fn report(&self, report: &SessionStateReport) {
        let Some(pane) = report.session else {
            if let Some(directory) = &report.working_directory {
                let _thread_gone = self.worktrees.send(WorktreeMessage::Report {
                    report: Box::new(report.clone()),
                    spellings: worktree_states::spellings(Path::new(directory)),
                });
            }
            return;
        };
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(registered) = registry.values().find(|it| it.pane == pane) {
            let _ended_meanwhile = registered
                .commands
                .send(SessionCommand::Report(Box::new(report.clone())));
        }
    }

    /// The worktrees a connection's git watch order names, whose states it
    /// is sent from then on. Their links are resolved off the async threads.
    pub(crate) async fn watch_worktrees(
        &self,
        connection: ConnectionId,
        frames: mpsc::Sender<Frame>,
        order: &GitWatchOrder,
    ) {
        let folders: Vec<PathBuf> = order
            .projects
            .iter()
            .flat_map(|project| project.worktrees.iter().map(|it| it.folder.clone()))
            .collect();
        let watched = tokio::task::spawn_blocking(move || {
            folders.into_iter().map(WatchedFolder::resolving).collect()
        })
        .await
        .unwrap_or_default();
        let _thread_gone = self.worktrees.send(WorktreeMessage::Watch {
            connection,
            frames,
            worktrees: watched,
        });
    }

    /// Whether a session's program is still running, which keeps a host's
    /// long-lived daemon up with no app connected.
    pub(crate) fn has_running_program(&self) -> bool {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        registry.values().any(|registered| !registered.has_exited)
    }

    pub(crate) fn set_seen_worktree(&self, connection: ConnectionId, worktree: Option<PathBuf>) {
        let _thread_gone = self.worktrees.send(WorktreeMessage::Seen {
            connection,
            worktree,
        });
    }

    /// A connection that went away is no longer sent anything.
    pub(crate) fn detach_everywhere(&self, connection: ConnectionId) {
        let _thread_gone = self.worktrees.send(WorktreeMessage::Forget(connection));
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        for registered in registry.values() {
            let _gone_already = registered
                .commands
                .send(SessionCommand::Detach { connection });
        }
    }

    /// Returns once every session is hung up and the integration's folder is
    /// gone; a session opened after is refused.
    pub(crate) async fn shut_down(&self) {
        let (done, finished) = oneshot::channel();
        if self.messages.send(ThreadMessage::ShutDown(done)).is_ok() {
            let _thread_gone = finished.await;
        }
    }
}

/// Owns the integration files, so they go at a shutdown or when the last
/// session handle does.
async fn run_sessions(
    mut messages: mpsc::UnboundedReceiver<ThreadMessage>,
    registry: Registry,
    mut integration: Option<IntegrationFiles>,
) {
    let mut is_shut_down = false;
    while let Some(message) = messages.recv().await {
        let request = match message {
            ThreadMessage::Open(request) => request,
            ThreadMessage::ShutDown(done) => {
                is_shut_down = true;
                integration = None;
                let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
                for registered in registry.values() {
                    let _ended_already = registered.commands.send(SessionCommand::Close);
                }
                let _asker_gone = done.send(());
                continue;
            }
        };
        if is_shut_down {
            let _asker_gone = request.reply.send(Err(RequestFailure::ShuttingDown));
            continue;
        }
        let started = Session::start(
            request.session,
            &request.launch,
            request.socket.as_deref(),
            integration.as_ref(),
        );
        let result = match started {
            Ok(session) => {
                let (commands, received) = mpsc::unbounded_channel();
                registry
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        request.session,
                        Registered {
                            pane: request.launch.pane,
                            commands,
                            has_exited: false,
                        },
                    );
                tokio::task::spawn_local(session.run(received, registry.clone()));
                Ok(())
            }
            Err(error) => Err(RequestFailure::LaunchFailed(error.to_string())),
        };
        let _asker_gone = request.reply.send(result);
    }
}
