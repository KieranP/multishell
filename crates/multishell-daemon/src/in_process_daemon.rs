//! This machine's daemon started inside the app, the two joined by a stream in memory.

use multishell_core::process_log::log_error;

use crate::client::{Client, ClientError};
use crate::connection::{AppPlace, serve};
use crate::daemon::{Daemon, DaemonSetup, LaunchFileFailure};
use crate::helper_link;
use crate::helper_socket::{SocketFailure, SocketFailureKind};

/// The duplex's buffer each way.
pub(crate) const IN_PROCESS_BUFFER: usize = 256 * 1024;

/// This machine's daemon, running inside the app.
pub struct InProcessDaemon {
    pub client: Client,
    /// Why the helper's socket is not served, where it was asked for and is not.
    pub socket_failure: Option<SocketFailure>,
    /// The first of several.
    pub launch_file_failure: Option<LaunchFileFailure>,
}

/// As `start_in_process`, for a caller that asked for no socket or needs none.
pub async fn connect_in_process(setup: DaemonSetup) -> Result<Client, ClientError> {
    Ok(start_in_process(setup).await?.client)
}

/// Starts this host's daemon inside the calling process and connects to it
/// over an in-memory duplex, so the local path speaks the wire format too.
pub async fn start_in_process(setup: DaemonSetup) -> Result<InProcessDaemon, ClientError> {
    let (daemon, failures) = Daemon::start(&setup).map_err(ClientError::DaemonDidNotStart)?;
    // Another copy holding the socket has the links too, its hooks going through them.
    let is_another_copys = failures
        .socket
        .as_ref()
        .is_some_and(|failure| failure.kind == SocketFailureKind::InUse);
    let link_failure = match (&setup.socket, &setup.helper) {
        (Some(socket), Some(helper)) if !is_another_copys => {
            helper_link::point_beside_socket(socket, helper)
        }
        _ => None,
    };
    let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
    tokio::spawn(async move {
        if let Err(error) = serve(daemon_end, daemon, AppPlace::ThisProcess).await {
            log_error("serving the app from this process", &error);
        }
    });
    Ok(InProcessDaemon {
        client: Client::connect(app_end).await?,
        socket_failure: failures.socket,
        launch_file_failure: link_failure.or(failures.launch_file),
    })
}
