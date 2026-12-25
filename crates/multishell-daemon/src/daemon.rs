//! One host's daemon: its sessions, the helper's socket, and the clients that
//! answer the helper's window requests. Every connection shares it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use multishell_core::process_log::log_error;
use tokio::sync::Notify;

use crate::agent_hooks;
use crate::control::{ControlRequest, SessionStateReport};
use crate::debug_counts::DebugCounters;
use crate::helper_socket::{
    SocketFailure, SocketFailureKind, SocketReplyChannel, UnixSocketServer,
};
use crate::installed_git::find_git_through_login_shell;
use crate::login_environment::LoginEnvironment;
use crate::running_operations::RunningOperations;
use crate::sessions::Sessions;
use crate::shell_integration::IntegrationFiles;
use crate::window_requests::WindowRequests;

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
    /// git and ssh as a terminal on the host finds them; off, git is the
    /// daemon's own and no ssh is asked of a remote's host, as a test wants.
    pub finds_tools_through_login_shell: bool,
}

/// A file a start writes for the shells and hooks to run by, which could not be written.
#[derive(Debug)]
pub struct LaunchFileFailure {
    pub path: PathBuf,
    pub error: io::Error,
}

/// What a start went on without.
#[derive(Debug)]
pub(crate) struct StartFailures {
    pub(crate) socket: Option<SocketFailure>,
    /// The first of several.
    pub(crate) launch_file: Option<LaunchFileFailure>,
}

#[derive(Clone)]
pub(crate) struct Daemon {
    pub(crate) sessions: Sessions,
    pub(crate) window_requests: WindowRequests,
    pub(crate) operations: RunningOperations,
    pub(crate) debug_counters: Arc<DebugCounters>,
    pub(crate) drops_directory: Option<PathBuf>,
    finds_tools_through_login_shell: bool,
    helper_socket: Arc<Mutex<Option<UnixSocketServer>>>,
    shutdown: Arc<Notify>,
}

impl Daemon {
    /// From inside a tokio runtime, which serves the socket. The terminals work without it and
    /// without the launch files, so each failure of theirs is logged and returned.
    pub(crate) fn start(setup: &DaemonSetup) -> io::Result<(Daemon, StartFailures)> {
        if setup.finds_tools_through_login_shell {
            find_git_through_login_shell();
        }
        let helper_folder = setup.helper.as_deref().and_then(|helper| {
            let socket = setup.socket.as_deref();
            let link = socket.and_then(agent_hooks::link_beside_socket);
            agent_hooks::folder_on_path(helper, link.as_deref())
        });
        let (integration, integration_failure) = match write_shell_integration(setup) {
            Ok(files) => (Some(files), None),
            Err(failure) => (None, Some(failure)),
        };
        let sessions = Sessions::start(helper_folder, integration)?;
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
        let link_failure = match (&setup.socket, &setup.helper) {
            (Some(socket), Some(helper)) if !is_another_copys => {
                agent_hooks::point_beside_socket(socket, helper)
            }
            _ => None,
        };
        let daemon = Daemon {
            sessions,
            window_requests,
            operations: RunningOperations::default(),
            debug_counters: Arc::default(),
            drops_directory: setup.drops_directory.clone(),
            finds_tools_through_login_shell: setup.finds_tools_through_login_shell,
            helper_socket: Arc::new(Mutex::new(helper_socket)),
            shutdown: Arc::default(),
        };
        Ok((
            daemon,
            StartFailures {
                socket: socket_failure,
                launch_file: link_failure.or(integration_failure),
            },
        ))
    }

    /// What ssh, asked about a remote's host, runs with; no tool is found where a
    /// test asks for none.
    pub(crate) async fn tool_environment(self) -> Arc<LoginEnvironment> {
        match self.finds_tools_through_login_shell {
            true => LoginEnvironment::of_this_host().await,
            false => Arc::new(LoginEnvironment::finding_no_tool()),
        }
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
        self.shutdown.notify_one();
    }

    /// A host's long-lived daemon ends once asked to shut down.
    /// Its one waiter is told of a shutdown that came before it waited too.
    pub(crate) async fn until_shut_down(&self) {
        self.shutdown.notified().await;
    }
}

fn write_shell_integration(setup: &DaemonSetup) -> Result<IntegrationFiles, LaunchFileFailure> {
    let helper = setup.helper.as_ref().map(|path| path.display().to_string());
    let folder = setup.integration_folder.as_deref();
    IntegrationFiles::write(helper.as_deref().unwrap_or_default(), folder).map_err(|error| {
        log_error("writing the shell integration", &error);
        LaunchFileFailure {
            path: folder.map_or_else(std::env::temp_dir, Path::to_path_buf),
            error,
        }
    })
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
