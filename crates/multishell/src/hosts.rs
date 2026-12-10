//! The machines whose terminals this app shows. So far only this one, whose
//! daemon runs inside the app and is reached over an in-memory duplex.

use gpui::{App, Global};
use multishell_daemon::{Client, ClientError, connect_in_process};
use tokio::runtime::Runtime;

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
    pub(crate) fn start(cx: &mut App) -> Result<(), HostsError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("multishell-daemon")
            .enable_all()
            .build()?;
        let local = runtime.block_on(connect_in_process())?;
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
