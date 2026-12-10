//! The machines whose terminals this app shows. So far only this one, whose
//! daemon runs inside the app and is reached over an in-memory duplex.

use std::path::PathBuf;

use gpui::{App, Global};
use multishell_daemon::{Client, ClientError, DaemonSetup, StatePaths, connect_in_process};
use tokio::runtime::Runtime;

use crate::app::log_error;
use crate::window_requests;

/// The helper Cargo builds beside the app; see multishell-cli's Cargo.toml.
const HELPER_FILE_NAME: &str = "multishell-cli";

/// The daemon's connection tasks run on this runtime; the client's futures
/// await only channels, so GPUI's executor polls them directly.
pub(crate) struct Hosts {
    _runtime: Runtime,
    local: Client,
}

impl Global for Hosts {}

#[derive(Debug, thiserror::Error)]
pub(crate) enum HostsError {
    #[error("starting the async runtime: {0}")]
    Runtime(#[from] std::io::Error),
    #[error(transparent)]
    Daemon(#[from] ClientError),
}

impl Hosts {
    /// The local daemon serves the helper's socket and hands the window its
    /// requests; quitting stops both and removes the shell integration's files.
    pub(crate) fn start(cx: &mut App) -> Result<(), HostsError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("multishell-daemon")
            .enable_all()
            .build()?;
        let local = runtime.block_on(connect_in_process(daemon_setup()))?;
        let requests = runtime.block_on(local.answer_window_requests())?;
        window_requests::answer_from(requests, local.clone(), cx);
        let quitting = local.clone();
        cx.on_app_quit(move |_| {
            let shut_down = quitting.shut_down();
            async move {
                if let Err(error) = shut_down.await {
                    log_error("shutting down this machine's terminal daemon", &error);
                }
            }
        })
        .detach();
        cx.set_global(Hosts {
            _runtime: runtime,
            local,
        });
        Ok(())
    }

    /// `None` when the daemon did not start, which `start` reported.
    pub(crate) fn local(cx: &App) -> Option<Client> {
        cx.try_global::<Hosts>().map(|hosts| hosts.local.clone())
    }
}

/// This build's socket, in a state folder made if missing, and the helper
/// beside the app, where one was built.
fn daemon_setup() -> DaemonSetup {
    let socket = StatePaths::for_this_build().and_then(|paths| {
        std::fs::create_dir_all(paths.directory())
            .inspect_err(|error| log_error("making the state folder", error))
            .ok()?;
        Some(paths.socket_file())
    });
    let helper = std::env::current_exe()
        .ok()
        .map(|app| app.with_file_name(HELPER_FILE_NAME))
        .filter(|helper: &PathBuf| helper.is_file());
    DaemonSetup { socket, helper }
}
