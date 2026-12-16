//! One host's daemon: its sessions, the helper's socket, and the clients that
//! answer the helper's window requests. Every connection shares it.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::agent_hooks;
use crate::control::{ControlRequest, SessionStateReport};
use crate::debug_counts::DebugCounters;
use crate::helper_socket::{
    SocketFailure, SocketFailureKind, SocketReplyChannel, UnixSocketServer,
};
use crate::login_environment::LoginEnvironment;
use crate::process_log::log_error;
use crate::services::{
    PullRequestWrites, ServiceStandIn, ServiceWatchSetup, ToolSource, environment_finding_no_tool,
};
use crate::sessions::Sessions;
use crate::window_requests::WindowRequests;
use crate::worktree_requests::RunningOperations;

/// Where the daemon serves the helper's socket and finds the helper.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaemonSetup {
    /// `None` serves no socket, so no hook can report; tests and tools.
    pub socket: Option<PathBuf>,
    /// The `multishell` the shell integration runs where it cannot write to
    /// the socket itself.
    pub helper: Option<PathBuf>,
    /// Where the files a session's shell and programs read go, kept after the
    /// daemon; `None` makes a temporary folder.
    pub integration_folder: Option<PathBuf>,
    /// Where notes for this host's agents go; `None` where the app writes
    /// them itself, on its own machine.
    pub drops_directory: Option<PathBuf>,
    /// git and the services' tools as a terminal on the host finds them; off,
    /// git is the daemon's own and no service is asked, as a test wants.
    pub finds_tools_through_login_shell: bool,
}

#[derive(Clone)]
pub(crate) struct Daemon {
    pub(crate) sessions: Sessions,
    pub(crate) window_requests: WindowRequests,
    pub(crate) operations: RunningOperations,
    pub(crate) debug_counters: Arc<DebugCounters>,
    pub(crate) drops_directory: Option<PathBuf>,
    pub(crate) pull_request_writes: PullRequestWrites,
    finds_tools_through_login_shell: bool,
    helper_socket: Arc<Mutex<Option<UnixSocketServer>>>,
    has_shut_down: Arc<AtomicBool>,
}

impl Daemon {
    /// From inside a tokio runtime, which serves the socket. A socket that
    /// will not start is returned and left out: the terminals work without it.
    pub(crate) fn start(setup: &DaemonSetup) -> io::Result<(Daemon, Option<SocketFailure>)> {
        if setup.finds_tools_through_login_shell {
            crate::git::find_git_through_login_shell();
        }
        let helper_folder = setup.helper.as_deref().and_then(|helper| {
            let socket = setup.socket.as_deref();
            let link = socket.and_then(agent_hooks::link_beside_socket);
            agent_hooks::folder_on_path(helper, link.as_deref())
        });
        let sessions = Sessions::start(
            setup.helper.as_deref(),
            helper_folder,
            setup.integration_folder.as_deref(),
        )?;
        let window_requests = WindowRequests::default();
        let served = setup
            .socket
            .clone()
            .map(|path| serve_helper_socket(path, &sessions, &window_requests))
            .transpose();
        let (helper_socket, socket_failure) = match served {
            Ok(server) => (server, None),
            Err(failure) => {
                log_error("serving the helper's socket", &failure);
                (None, Some(failure))
            }
        };
        // Another copy holding the socket has the links too, its hooks going through them.
        let is_another_copys = socket_failure
            .as_ref()
            .is_some_and(|failure| failure.kind == SocketFailureKind::InUse);
        if let (Some(socket), Some(helper)) = (&setup.socket, &setup.helper)
            && !is_another_copys
        {
            agent_hooks::point_beside_socket(socket, helper);
        }
        let daemon = Daemon {
            sessions,
            window_requests,
            operations: RunningOperations::default(),
            debug_counters: Arc::default(),
            drops_directory: setup.drops_directory.clone(),
            pull_request_writes: PullRequestWrites::default(),
            finds_tools_through_login_shell: setup.finds_tools_through_login_shell,
            helper_socket: Arc::new(Mutex::new(helper_socket)),
            has_shut_down: Arc::default(),
        };
        Ok((daemon, socket_failure))
    }

    pub(crate) fn service_watch_setup(
        &self,
        stand_in: Option<Arc<ServiceStandIn>>,
    ) -> ServiceWatchSetup {
        let environment = match self.finds_tools_through_login_shell {
            true => None,
            false => Some(Arc::new(environment_finding_no_tool())),
        };
        ServiceWatchSetup {
            environment,
            writes: self.pull_request_writes.clone(),
            stand_in,
            ..ServiceWatchSetup::default()
        }
    }

    /// Where a connection's request finds the services' tools, none of them
    /// where a test asks for none.
    pub(crate) async fn service_tools(&self, stand_in: Option<Arc<ServiceStandIn>>) -> ToolSource {
        if let Some(stand_in) = stand_in {
            return ToolSource::StandIn(stand_in);
        }
        ToolSource::LoginShell(match self.finds_tools_through_login_shell {
            true => LoginEnvironment::of_this_host().await,
            false => Arc::new(environment_finding_no_tool()),
        })
    }

    /// Answered once the shell has, so what is looked for next is looked for on
    /// its PATH. Never the account's shell in a test.
    pub(crate) async fn ask_login_shell_again(&self) {
        if self.finds_tools_through_login_shell {
            LoginEnvironment::ask_this_host_again().await;
        }
    }

    /// Where the sessions' hooks report, while it is served.
    pub(crate) fn socket_path(&self) -> Option<PathBuf> {
        self.helper_socket
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|server| server.path().to_owned())
    }

    /// The socket goes first, so no hook reports into a session being hung up.
    pub(crate) async fn shut_down(&self) {
        let server = self
            .helper_socket
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(server) = server {
            server.stop();
        }
        self.sessions.shut_down().await;
        self.has_shut_down.store(true, Ordering::SeqCst);
    }

    /// A host's long-lived daemon ends once asked to shut down.
    pub(crate) fn has_shut_down(&self) -> bool {
        self.has_shut_down.load(Ordering::SeqCst)
    }
}

fn serve_helper_socket(
    path: PathBuf,
    sessions: &Sessions,
    window_requests: &WindowRequests,
) -> Result<UnixSocketServer, SocketFailure> {
    let (sessions, window_requests) = (sessions.clone(), window_requests.clone());
    let server = UnixSocketServer::new(path, move |line, channel| {
        take_line(&line, channel, &sessions, &window_requests);
    });
    server.start()?;
    Ok(server)
}

/// A report goes to its session; a request to a window. Anything else gets
/// no answer, which the helper reads as an app older than itself.
fn take_line(
    line: &str,
    channel: &SocketReplyChannel<'_>,
    sessions: &Sessions,
    window_requests: &WindowRequests,
) {
    if let Some(report) = SessionStateReport::parse(line) {
        sessions.report(&report);
        return;
    }
    let Some(request) = ControlRequest::parse(line) else {
        return;
    };
    if let Some(reply) = channel.open() {
        window_requests.forward(request, reply);
    }
}
