//! The app's side of a host reached over ssh: this build found on it or copied
//! there, then a connection to its long-lived daemon, made again whenever it
//! drops. Docs/design/remote-hosts.md says what a user sees.

mod build_shelf;
mod hosts_stand_in;
mod ssh_commands;

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::sync::{oneshot, watch};

pub(crate) use build_shelf::is_build_id;
pub use build_shelf::{BuildShelf, HostSystem};
pub use hosts_stand_in::HostsStandIn;
pub(crate) use ssh_commands::INSTALL_FOLDER;

use crate::client::Client;
use crate::executable::find_executable;
use crate::host_daemon::STDIO_MARKER;
use crate::process::{
    Child, Launch, PipedProgram, ProgramOutput, hang_up, run_to_end, wait_for_exit,
};
use build_shelf::Build;
use ssh_commands::{install_arguments, parse_probe, probe_command, relay_command, ssh_arguments};

/// The wait after a failed try, doubling to the last.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
/// Past this much before the relay's marker, what ssh prints is not a daemon.
const MOST_NOISE_BEFORE_MARKER: usize = 64 * 1024;
const MARKER_WAIT: Duration = Duration::from_secs(30);

/// A host as the user named it, and what reaching it takes.
#[derive(Clone, Debug)]
pub struct RemoteHost {
    /// As `ssh` takes it: `build-box`, `me@10.0.0.5`.
    pub destination: String,
    pub ssh: PathBuf,
    pub builds: BuildShelf,
    /// Sent to the host's daemon before anyone else can ask anything of it.
    pub stand_in: HostsStandIn,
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

#[derive(Debug, thiserror::Error)]
pub enum RemoteFailure {
    #[error("a host's name may not start with -")]
    BadDestination,
    #[error("ssh could not run: {0}")]
    SshDidNotStart(io::Error),
    #[error("{0}")]
    Unreachable(String),
    #[error("this app has no build of multishell for {0}")]
    NoBuild(HostSystem),
    #[error("reading this app's build: {0}")]
    BuildUnread(io::Error),
    #[error("copying multishell to the host failed: {0}")]
    InstallFailed(String),
    #[error("the host's daemon did not answer: {0}")]
    NoDaemon(String),
}

/// `ssh` from this process's PATH.
pub fn ssh_on_path() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| find_executable("ssh", &path))
}

/// A host kept connected while this lives. Dropped, the connection ends and
/// its ssh is hung up, whoever still waits on the status, which then ends.
pub struct HostLink {
    pub status: watch::Receiver<HostStatus>,
    _wanted: oneshot::Sender<()>,
}

/// Keeps a connection to the host, trying again after a failure or a drop,
/// until the link is dropped.
pub fn keep_connected(host: RemoteHost) -> HostLink {
    let (status, receiver) = watch::channel(HostStatus::Connecting);
    let (wanted, mut unwanted) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let mut wait = FIRST_RETRY;
        loop {
            status.send_replace(HostStatus::Connecting);
            let connecting = connect(&host, || {
                status.send_replace(HostStatus::Installing);
            });
            let connected = tokio::select! {
                connected = connecting => connected,
                _ = &mut unwanted => return,
            };
            match connected {
                Ok(connection) => {
                    wait = FIRST_RETRY;
                    host.stand_in.send_first(&connection.client, || {
                        status.send_replace(HostStatus::Connected(connection.client.clone()));
                    });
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
                    // A dropped connection is tried again at once.
                    continue;
                }
                Err(failure) => {
                    status.send_replace(HostStatus::Unreachable(failure.to_string()));
                }
            }
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = &mut unwanted => return,
            }
            wait = (wait * 2).min(LAST_RETRY);
        }
    });
    HostLink {
        status: receiver,
        _wanted: wanted,
    }
}

/// A connection to a host's daemon and the ssh carrying it.
struct RemoteConnection {
    client: Client,
    ssh: Child,
}

impl RemoteConnection {
    /// Hangs up on ssh, which has usually gone already, and reaps it.
    async fn end(self) {
        drop(self.client);
        hang_up(self.ssh.pid);
        let _reaped = wait_for_exit(self.ssh).await;
    }
}

/// Finds this build on the host, copying it there where it is missing, then
/// connects to the host's daemon through it.
async fn connect(
    host: &RemoteHost,
    on_install: impl FnOnce(),
) -> Result<RemoteConnection, RemoteFailure> {
    if host.destination.starts_with('-') {
        return Err(RemoteFailure::BadDestination);
    }
    let probed = run_ssh(host, &probe_command()).await?;
    let probe = parse_probe(&probed.standard_output)
        .filter(|_| probed.succeeded())
        .ok_or_else(|| RemoteFailure::Unreachable(said_by(&probed)))?;
    let builds = host.builds.clone();
    let system = probe.system.clone();
    let build = tokio::task::spawn_blocking(move || builds.build_for(&system))
        .await
        .map_err(|error| RemoteFailure::BuildUnread(io::Error::other(error)))?
        .map_err(RemoteFailure::BuildUnread)?
        .ok_or(RemoteFailure::NoBuild(probe.system))?;
    if !probe.installed.contains(&build.id) {
        on_install();
        install(host, &build).await?;
    }
    open_relay(host, &build.id).await
}

fn ssh_launch<'a>(host: &'a RemoteHost, arguments: &'a [String]) -> Launch<'a> {
    Launch {
        program: &host.ssh,
        argument_zero: OsString::from("ssh"),
        arguments,
        directory: Path::new("/"),
        environment: &[],
        removed: &[],
    }
}

async fn run_ssh(host: &RemoteHost, command: &str) -> Result<ProgramOutput, RemoteFailure> {
    let arguments = ssh_arguments(&host.destination, command);
    run_to_end(&ssh_launch(host, &arguments))
        .await
        .map_err(RemoteFailure::SshDidNotStart)
}

/// What ssh or the host said of a failure, else how it ended.
fn said_by(output: &ProgramOutput) -> String {
    let said = String::from_utf8_lossy(&output.standard_error)
        .trim()
        .to_owned();
    if said.is_empty() {
        format!("ssh ended with {:?}", output.exit)
    } else {
        said
    }
}

async fn install(host: &RemoteHost, build: &Build) -> Result<(), RemoteFailure> {
    let arguments = install_arguments(&host.destination, &build.id, build.length);
    let (program, pipes, ssh) = PipedProgram::start(&ssh_launch(host, &arguments))
        .map_err(RemoteFailure::SshDidNotStart)?;
    let file = build.file.clone();
    let copying = tokio::task::spawn_blocking(move || copy_into(&file, pipes.input, pipes.output));
    let exit = wait_for_exit(ssh).await;
    let copied = copying.await.map_err(io::Error::other).and_then(|it| it);
    let said = String::from_utf8_lossy(&program.standard_error().await)
        .trim()
        .to_owned();
    match (exit, copied) {
        (Ok(crate::protocol::SessionExit::Code(0)), Ok(())) => Ok(()),
        (exit, copied) => Err(RemoteFailure::InstallFailed(match copied {
            Err(error) if said.is_empty() => error.to_string(),
            _ if said.is_empty() => format!("ssh ended with {exit:?}"),
            _ => said,
        })),
    }
}

/// The build into ssh's input, which is then closed; its output is drained
/// so ssh never waits on a full pipe.
fn copy_into(file: &Path, input: OwnedFd, output: OwnedFd) -> io::Result<()> {
    let draining = std::thread::spawn(move || {
        let mut sink = Vec::new();
        let _ended = std::fs::File::from(output).read_to_end(&mut sink);
    });
    let mut input = std::fs::File::from(input);
    let copied = std::fs::File::open(file).and_then(|mut build| io::copy(&mut build, &mut input));
    drop(input);
    let _drained = draining.join();
    copied.map(drop)
}

async fn open_relay(host: &RemoteHost, id: &str) -> Result<RemoteConnection, RemoteFailure> {
    let arguments = ssh_arguments(&host.destination, &relay_command(id));
    let (program, pipes, ssh) = PipedProgram::start(&ssh_launch(host, &arguments))
        .map_err(RemoteFailure::SshDidNotStart)?;
    let connected = async {
        let mut output = pipe::Receiver::from_owned_fd(pipes.output)?;
        let input = pipe::Sender::from_owned_fd(pipes.input)?;
        tokio::time::timeout(MARKER_WAIT, skip_to_marker(&mut output))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        Client::connect(tokio::io::join(output, input))
            .await
            .map_err(io::Error::other)
    };
    match connected.await {
        Ok(client) => Ok(RemoteConnection { client, ssh }),
        Err(error) => {
            hang_up(ssh.pid);
            let _reaped = wait_for_exit(ssh).await;
            let said = String::from_utf8_lossy(&program.standard_error().await)
                .trim()
                .to_owned();
            Err(RemoteFailure::NoDaemon(if said.is_empty() {
                error.to_string()
            } else {
                said
            }))
        }
    }
}

/// Reads past whatever a startup file printed, up to the relay's marker.
async fn skip_to_marker(output: &mut pipe::Receiver) -> io::Result<()> {
    let mut seen: Vec<u8> = Vec::new();
    loop {
        let byte = output.read_u8().await?;
        seen.push(byte);
        if seen.ends_with(STDIO_MARKER) {
            return Ok(());
        }
        if seen.len() > MOST_NOISE_BEFORE_MARKER {
            return Err(io::Error::other("ssh printed no daemon's marker"));
        }
    }
}
