//! The app's side of a host over ssh: this build found or copied there, then a connection to its
//! daemon, made again whenever it drops. See docs/design/remote-hosts.md.

mod build_shelf;
mod reaching;
mod ssh_commands;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use multishell_subprocess::executable::find_on_own_path;
use tokio::sync::{Notify, oneshot, watch};
use tokio::time::Instant;

pub use build_shelf::BuildShelf;
pub(crate) use build_shelf::is_build_id;
pub(crate) use ssh_commands::{INSTALL_FOLDER, is_copied_build};

use crate::client::Client;
use reaching::{ANSWER_LIMITS, connect};

/// The wait after a failed try, doubling to the last.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
/// A connection that lasted this long worked, so its drop is no reason to wait.
const STEADY_AFTER: Duration = Duration::from_secs(10);

/// A host as the user named it, and what reaching it takes.
#[derive(Clone, Debug)]
pub struct RemoteHost {
    /// As `ssh` takes it: `build-box`, `me@10.0.0.5`.
    pub destination: String,
    pub ssh: PathBuf,
    pub builds: BuildShelf,
}

/// Where a host's connection stands; each change replaces the last.
#[derive(Clone)]
pub enum HostStatus {
    /// Reaching the host over ssh, or its daemon.
    Connecting,
    /// Copying this build to the host.
    Installing,
    Connected(Client),
    /// The last try failed, in these words; another follows.
    Unreachable(String),
}

/// `ssh` from this process's PATH.
pub fn ssh_on_path() -> Option<PathBuf> {
    find_on_own_path("ssh")
}

/// A host kept connected while this lives. Dropped, the connection ends and
/// its ssh is hung up, whoever still waits on the status, which then ends.
pub struct HostLink {
    pub status: watch::Receiver<HostStatus>,
    asked_now: Arc<Notify>,
    _wanted: oneshot::Sender<()>,
}

impl HostLink {
    /// Ends the wait between two tries, where one is under way.
    pub fn try_now(&self) {
        self.asked_now.notify_waiters();
    }
}

#[cfg(feature = "test-support")]
impl HostLink {
    /// At `status` for good, with no ssh behind it.
    pub fn standing_at(status: HostStatus) -> HostLink {
        HostLink {
            status: watch::channel(status).1,
            asked_now: Arc::default(),
            _wanted: oneshot::channel().0,
        }
    }

    /// At each `status` in turn, with no ssh behind it.
    pub fn following(status: watch::Receiver<HostStatus>) -> HostLink {
        HostLink {
            status,
            asked_now: Arc::default(),
            _wanted: oneshot::channel().0,
        }
    }
}

/// Keeps a connection to the host, trying again after a failure or a drop,
/// until the link is dropped.
pub fn keep_connected(host: RemoteHost) -> HostLink {
    let (status, receiver) = watch::channel(HostStatus::Connecting);
    let (wanted, mut unwanted) = oneshot::channel::<()>();
    let asked_now = Arc::new(Notify::new());
    let asking = asked_now.clone();
    tokio::spawn(async move {
        let mut wait = FIRST_RETRY;
        loop {
            status.send_replace(HostStatus::Connecting);
            let connecting = connect(&host, &ANSWER_LIMITS, || {
                status.send_replace(HostStatus::Installing);
            });
            let connected = tokio::select! {
                connected = connecting => connected,
                _ = &mut unwanted => return,
            };
            // Made before the status is told, so that no `try_now` it brings on is missed.
            let asked_now = asking.notified();
            match connected {
                Ok(connection) => {
                    let connected_at = Instant::now();
                    status.send_replace(HostStatus::Connected(connection.client.clone()));
                    let is_wanted = tokio::select! {
                        () = connection.client.closed() => true,
                        _ = &mut unwanted => false,
                    };
                    if !is_wanted {
                        connection.end().await;
                        return;
                    }
                    status.send_replace(HostStatus::Connecting);
                    connection.end().await;
                    if connected_at.elapsed() >= STEADY_AFTER {
                        wait = FIRST_RETRY;
                        continue;
                    }
                }
                Err(failure) => {
                    status.send_replace(HostStatus::Unreachable(failure.to_string()));
                }
            }
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = asked_now => {}
                _ = &mut unwanted => return,
            }
            wait = (wait * 2).min(LAST_RETRY);
        }
    });
    HostLink {
        status: receiver,
        asked_now,
        _wanted: wanted,
    }
}

#[cfg(test)]
mod tests;
