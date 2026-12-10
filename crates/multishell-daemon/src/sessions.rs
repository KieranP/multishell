//! Every terminal session on this host. libghostty's terminal is not `Send`,
//! so each session is a task on one thread of their own, reached by channels.

mod screen;
mod session;

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{mpsc, oneshot};
use tokio::task::LocalSet;

use crate::connection::ConnectionId;
use crate::protocol::{Frame, RequestFailure, RequestId, SessionId, SessionLaunch, TerminalSize};
use session::Session;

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
    Close,
}

type Registry = Arc<Mutex<HashMap<SessionId, mpsc::UnboundedSender<SessionCommand>>>>;

struct OpenRequest {
    session: SessionId,
    launch: SessionLaunch,
    reply: oneshot::Sender<Result<(), RequestFailure>>,
}

/// A handle on the sessions' thread; clones share it, and it ends with the last.
#[derive(Clone)]
pub(crate) struct Sessions {
    opens: mpsc::UnboundedSender<OpenRequest>,
    registry: Registry,
    next_session: Arc<AtomicU64>,
}

impl Sessions {
    pub(crate) fn start() -> io::Result<Sessions> {
        let (opens, open_requests) = mpsc::unbounded_channel();
        let registry = Registry::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let thread_registry = registry.clone();
        std::thread::Builder::new()
            .name("multishell-sessions".to_owned())
            .spawn(move || {
                LocalSet::new().block_on(&runtime, run_sessions(open_requests, thread_registry));
            })?;
        Ok(Sessions {
            opens,
            registry,
            next_session: Arc::new(AtomicU64::new(1)),
        })
    }

    pub(crate) async fn open(&self, launch: SessionLaunch) -> Result<SessionId, RequestFailure> {
        let session = SessionId(self.next_session.fetch_add(1, Ordering::Relaxed));
        let (reply, opened) = oneshot::channel();
        self.opens
            .send(OpenRequest {
                session,
                launch,
                reply,
            })
            .map_err(|_| RequestFailure::ShuttingDown)?;
        opened.await.map_err(|_| RequestFailure::ShuttingDown)??;
        Ok(session)
    }

    pub(crate) fn send(
        &self,
        session: SessionId,
        command: SessionCommand,
    ) -> Result<(), RequestFailure> {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        registry
            .get(&session)
            .and_then(|commands| commands.send(command).ok())
            .ok_or(RequestFailure::NoSuchSession(session))
    }

    /// A connection that went away is no longer sent anything.
    pub(crate) fn detach_everywhere(&self, connection: ConnectionId) {
        let registry = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        for commands in registry.values() {
            let _gone_already = commands.send(SessionCommand::Detach { connection });
        }
    }
}

async fn run_sessions(mut open_requests: mpsc::UnboundedReceiver<OpenRequest>, registry: Registry) {
    while let Some(request) = open_requests.recv().await {
        let started = Session::start(request.session, &request.launch);
        let result = match started {
            Ok(session) => {
                let (commands, received) = mpsc::unbounded_channel();
                registry
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(request.session, commands);
                tokio::task::spawn_local(session.run(received, registry.clone()));
                Ok(())
            }
            Err(error) => Err(RequestFailure::LaunchFailed(error.to_string())),
        };
        let _asker_gone = request.reply.send(result);
    }
}
