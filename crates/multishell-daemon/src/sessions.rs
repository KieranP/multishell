//! Every terminal session on this host. libghostty's terminal is not `Send`,
//! so each session is a task on one thread of their own, reached by channels.

mod agent_states;
mod history_compression;
mod login_program;
mod named_images;
mod password_prompt;
mod screen;
mod session;
mod session_environment;
mod session_output;
mod session_state;
mod state_wakes;
#[cfg(target_os = "macos")]
mod system_language;
mod terminal_identity;
mod working_directory;
mod worktree_states;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use multishell_core::shared::system_words::system_words;
use multishell_core::shared::terminal::{SessionColors, TerminalRules, TerminalSize};
use tokio::sync::{mpsc, oneshot};
use tokio::task::LocalSet;
use tokio::time::Instant;
use uuid::Uuid;

use crate::blocking_work::on_blocking_thread;
use crate::connection::ConnectionId;
use crate::control::SessionStateReport;
use crate::debug_counts::SessionUsage;
use crate::git_watch::GitWatchOrder;
use crate::protocol::{Frame, RequestFailure, RequestId, SessionId, SessionLaunch};
use crate::shell_integration::IntegrationFiles;
pub use screen::held_memory;
use session::Session;
use session_environment::SessionAccess;
pub use session_output::SESSION_OUTPUT_THREAD_NAME;
use worktree_states::{WorktreeMessage, WorktreeStates};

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
    SetVisible {
        connection: ConnectionId,
        is_visible: bool,
    },
    SetColors(SessionColors),
    SetRules(TerminalRules),
    ClearState,
    /// Ghostty's `clear_screen`: ignored on the other screen.
    ClearScreen,
    /// Ghostty's `reset`.
    ResetScreen,
    /// What a hook or the shell's integration reported over the helper's socket.
    Report(Box<SessionStateReport>),
    /// How much its screen and scrollback hold; no answer where it cannot say.
    ReadMemory(oneshot::Sender<u64>),
    Close,
}

/// A running session's commands, and the pane its reports name.
struct Registered {
    pane: Uuid,
    pid: i32,
    commands: mpsc::UnboundedSender<SessionCommand>,
    /// Its program has ended; the session stays until closed, to be attached to.
    has_exited: bool,
}

type Registry = Arc<Mutex<HashMap<SessionId, Registered>>>;

struct OpenRequest {
    session: SessionId,
    launch: SessionLaunch,
    has_directory: bool,
    /// The helper's socket the session's hooks report to, where one is served.
    socket: Option<PathBuf>,
    reply: oneshot::Sender<Result<SessionId, RequestFailure>>,
}

/// One held up by a full client queue is not waited for past this, as the
/// debug tools ask every second.
const MEMORY_WAIT: Duration = Duration::from_millis(250);

/// The thread every local terminal's output is parsed on, as the debug tools
/// tell it from the rest.
pub const SESSIONS_THREAD_NAME: &str = "multishell-sessions";

/// What the sessions' thread is asked.
enum ThreadMessage {
    Open(Box<OpenRequest>),
    /// Hangs up every session.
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
    is_folder: fn(&Path) -> bool,
}

impl Sessions {
    #[cfg(test)]
    pub(crate) fn asking_of_folders_with(self, is_folder: fn(&Path) -> bool) -> Sessions {
        Sessions { is_folder, ..self }
    }

    /// `helper_folder` is where a pane finds `multishell`. With no `integration` a shell still
    /// starts, plain.
    pub(crate) fn start(
        helper_folder: Option<PathBuf>,
        integration: Option<IntegrationFiles>,
    ) -> io::Result<Sessions> {
        let (messages, received) = mpsc::unbounded_channel();
        let (worktrees, worktree_messages) = mpsc::unbounded_channel();
        let registry = Registry::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let thread_registry = registry.clone();
        std::thread::Builder::new()
            .name(SESSIONS_THREAD_NAME.to_owned())
            .spawn(move || {
                let local = LocalSet::new();
                local.spawn_local(WorktreeStates::default().run(worktree_messages));
                local.block_on(
                    &runtime,
                    run_sessions(received, thread_registry, integration, helper_folder),
                );
            })?;
        Ok(Sessions {
            messages,
            worktrees,
            registry,
            next_session: Arc::new(AtomicU64::new(first_session_id())),
            is_folder: Path::is_dir,
        })
    }

    /// The pane's session where its program still runs, as after the app relaunched; one that has
    /// ended is closed, so the pane starts afresh and its reports reach the new one.
    pub(crate) async fn open(
        &self,
        launch: SessionLaunch,
        socket: Option<PathBuf>,
    ) -> Result<SessionId, RequestFailure> {
        let (is_folder, directory) = (self.is_folder, launch.directory.clone());
        // Off the sessions' thread, as a mount that has stopped answering would hold up each.
        let has_directory = on_blocking_thread(move || is_folder(&directory))
            .await
            .unwrap_or(false);
        let session = SessionId(self.next_session.fetch_add(1, Ordering::Relaxed));
        let (reply, opened) = oneshot::channel();
        self.messages
            .send(ThreadMessage::Open(Box::new(OpenRequest {
                session,
                launch,
                has_directory,
                socket,
                reply,
            })))
            .map_err(|_| RequestFailure::ShuttingDown)?;
        opened.await.map_err(|_| RequestFailure::ShuttingDown)?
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

    /// Ends each session of the pane's, one whose program has ended included.
    pub(crate) fn close_pane(&self, pane: Uuid) {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        for registered in registry.values().filter(|it| it.pane == pane) {
            let _closed_already = registered.commands.send(SessionCommand::Close);
        }
    }

    /// To the pane the report names, dropped where it runs no such pane, as any process may write a
    /// line. One naming only a directory marks the worktree holding it.
    pub(crate) fn report(&self, report: &SessionStateReport) {
        let Some(pane) = report.session else {
            if let Some(directory) = &report.working_directory {
                let _thread_gone = self.worktrees.send(WorktreeMessage::Report {
                    report: Box::new(report.clone()),
                    directory: PathBuf::from(directory),
                });
            }
            return;
        };
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(registered) = reported_to(&registry, pane) {
            let _ended_meanwhile = registered
                .commands
                .send(SessionCommand::Report(Box::new(report.clone())));
        }
    }

    /// The worktrees a connection's git watch order names, whose states it
    /// is sent from then on.
    pub(crate) fn watch_worktrees(
        &self,
        connection: ConnectionId,
        frames: mpsc::Sender<Frame>,
        order: &GitWatchOrder,
    ) {
        let folders = order
            .projects
            .iter()
            .flat_map(|project| project.worktrees.iter().map(|it| it.folder.clone()))
            .collect();
        let _thread_gone = self.worktrees.send(WorktreeMessage::Watch {
            connection,
            frames,
            folders,
        });
    }

    /// Whether a session's program is still running, which keeps a host's
    /// long-lived daemon up with no app connected.
    pub(crate) fn has_running_program(&self) -> bool {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        registry.values().any(|registered| !registered.has_exited)
    }

    /// Each session's program and what its terminal holds.
    pub(crate) async fn usages(&self) -> Vec<SessionUsage> {
        let asked: Vec<_> = {
            let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
            registry
                .iter()
                .map(|(&session, registered)| {
                    let (answer, memory) = oneshot::channel();
                    let _ended_meanwhile =
                        registered.commands.send(SessionCommand::ReadMemory(answer));
                    let pid = (!registered.has_exited).then_some(registered.pid);
                    (session, pid, memory)
                })
                .collect()
        };
        let deadline = Instant::now() + MEMORY_WAIT;
        let mut usages = Vec::with_capacity(asked.len());
        for (session, pid, memory) in asked {
            let answered = tokio::time::timeout_at(deadline, memory).await;
            usages.push(SessionUsage {
                session,
                pid,
                terminal_memory: answered.ok().and_then(Result::ok),
            });
        }
        usages
    }

    pub(crate) fn set_seen_worktree(&self, connection: ConnectionId, worktree: Option<PathBuf>) {
        let _thread_gone = self.worktrees.send(WorktreeMessage::Seen {
            connection,
            worktree,
        });
    }

    /// The user's own clear of a worktree's dot, its panes' left alone.
    pub(crate) fn clear_worktree_state(&self, worktree: PathBuf) {
        let _thread_gone = self.worktrees.send(WorktreeMessage::Clear(worktree));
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

    /// Returns once each session is told to close, without waiting on one held
    /// up by a full client queue, and the integration's folder is gone.
    pub(crate) async fn shut_down(&self) {
        let (done, finished) = oneshot::channel();
        if self.messages.send(ThreadMessage::ShutDown(done)).is_ok() {
            let _thread_gone = finished.await;
        }
    }
}

/// An ended session stays registered until its task has closed, so the pane
/// may have one closing beside the one that replaced it.
fn reopened_in(registry: &HashMap<SessionId, Registered>, pane: Uuid) -> Option<SessionId> {
    let mut ended = Vec::new();
    for (session, registered) in registry.iter().filter(|(_, it)| it.pane == pane) {
        if !registered.has_exited {
            return Some(*session);
        }
        ended.push(registered);
    }
    for registered in ended {
        let _closed_already = registered.commands.send(SessionCommand::Close);
    }
    None
}

fn reported_to(registry: &HashMap<SessionId, Registered>, pane: Uuid) -> Option<&Registered> {
    let mut panes = registry.values().filter(|it| it.pane == pane);
    let first = panes.next()?;
    if !first.has_exited {
        return Some(first);
    }
    panes.find(|it| !it.has_exited).or(Some(first))
}

/// A random start, so a pane holding an id from a daemon since restarted
/// reaches no session of this one; 52 bits leave room to count up.
fn first_session_id() -> u64 {
    (Uuid::new_v4().as_u64_pair().0 >> 12).max(1)
}

/// Owns the integration files, so they go at a shutdown or when the last
/// session handle does.
async fn run_sessions(
    mut messages: mpsc::UnboundedReceiver<ThreadMessage>,
    registry: Registry,
    mut integration: Option<IntegrationFiles>,
    helper_folder: Option<PathBuf>,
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
        // Checked here, where opens take turns, so two connections opening one pane share it.
        let running = reopened_in(
            &registry.lock().unwrap_or_else(PoisonError::into_inner),
            request.launch.pane,
        );
        if let Some(running) = running {
            let _asker_gone = request.reply.send(Ok(running));
            continue;
        }
        let started = Session::start(
            request.session,
            &request.launch,
            request.has_directory,
            SessionAccess {
                socket: request.socket.as_deref(),
                integration: integration.as_ref(),
                helper_folder: helper_folder.as_deref(),
            },
        );
        let result = match started {
            Ok(session) => {
                let pid = session.pid();
                let (commands, received) = mpsc::unbounded_channel();
                registry
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        request.session,
                        Registered {
                            pane: request.launch.pane,
                            pid,
                            commands,
                            has_exited: false,
                        },
                    );
                tokio::task::spawn_local(session.run(received, registry.clone()));
                Ok(request.session)
            }
            Err(error) => Err(launch_failure(&error)),
        };
        let _asker_gone = request.reply.send(result);
    }
}

fn launch_failure(error: &io::Error) -> RequestFailure {
    match error.raw_os_error() {
        Some(errno @ (libc::EMFILE | libc::ENFILE)) => RequestFailure::TooManyOpenFiles { errno },
        _ => RequestFailure::LaunchFailed(system_words(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::shell_script_in;

    #[test]
    fn a_launch_with_no_descriptor_left_is_told_apart_from_any_other_failure() {
        let failure = |errno| launch_failure(&io::Error::from_raw_os_error(errno));
        let no_descriptor = RequestFailure::TooManyOpenFiles {
            errno: libc::EMFILE,
        };
        assert_eq!(failure(libc::EMFILE), no_descriptor);
        assert!(matches!(
            failure(libc::ENOENT),
            RequestFailure::LaunchFailed(_)
        ));
    }

    fn registered(pane: Uuid, has_exited: bool) -> Registered {
        let (commands, _) = mpsc::unbounded_channel();
        Registered {
            pane,
            pid: 1,
            commands,
            has_exited,
        }
    }

    #[test]
    fn a_pane_opened_again_while_its_ended_session_closes_finds_its_running_one() {
        let pane = Uuid::new_v4();
        // Each map hashes with its own seed, so some runs list the ended one first.
        for _ in 0..64 {
            let registry = HashMap::from([
                (SessionId(1), registered(pane, true)),
                (SessionId(2), registered(pane, false)),
            ]);
            assert_eq!(reopened_in(&registry, pane), Some(SessionId(2)));
        }
    }

    #[tokio::test]
    async fn a_pane_opened_from_two_connections_at_once_gets_one_session() {
        let home = tempfile::tempdir().unwrap();
        let sessions = Sessions::start(
            None,
            IntegrationFiles::write("", Some(&home.path().join("integration"))).ok(),
        )
        .unwrap();
        let launch = shell_script_in(home.path(), "read line");

        let (first, second) = tokio::join!(
            sessions.open(launch.clone(), None),
            sessions.open(launch, None)
        );

        sessions.shut_down().await;
        assert_eq!(first.unwrap(), second.unwrap());
    }

    #[test]
    fn a_report_for_a_pane_reaches_its_running_session_not_the_ended_one_closing() {
        let pane = Uuid::new_v4();
        for _ in 0..64 {
            let registry = HashMap::from([
                (SessionId(1), registered(pane, true)),
                (SessionId(2), registered(pane, false)),
            ]);
            let reached = reported_to(&registry, pane).map(|it| it.has_exited);
            assert_eq!(reached, Some(false));
        }
    }
}
