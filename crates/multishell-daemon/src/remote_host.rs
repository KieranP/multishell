//! The app's side of a host over ssh: this build found or copied there, then a connection to its
//! daemon, made again whenever it drops. See docs/design/remote-hosts.md.

mod build_shelf;
mod ssh_commands;

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use multishell_core::shared::system_words::system_words;
use multishell_subprocess::executable::find_executable;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::process_group::hang_up_group;
use multishell_subprocess::program_exit::{Child, ProgramExit, wait_for_exit};
use multishell_subprocess::program_output::{CapturedProgram, PipedProgram, ProgramOutput};
use multishell_subprocess::running_program::RunningProgram;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::sync::{Notify, oneshot, watch};
use tokio::time::{Instant, timeout};

pub use build_shelf::BuildShelf;
pub(crate) use build_shelf::is_build_id;
pub(crate) use ssh_commands::INSTALL_FOLDER;

use crate::blocking_work::on_blocking_thread;
use crate::client::Client;
use crate::host_daemon::STDIO_MARKER;
use build_shelf::{Build, HostSystem};
use ssh_commands::{install_arguments, parse_probe, probe_command, relay_command, ssh_arguments};

/// The wait after a failed try, doubling to the last.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
/// A connection that lasted this long worked, so its drop is no reason to wait.
const STEADY_AFTER: Duration = Duration::from_secs(10);
/// Past this much before the relay's marker, what ssh prints is not a daemon.
const MOST_NOISE_BEFORE_MARKER: usize = 64 * 1024;

/// How long each step of reaching a host may go without an answer.
#[derive(Clone, Copy)]
struct AnswerLimits {
    probe: Duration,
    /// Between one piece of the build going out and the next, never for the whole.
    copy_progress: Duration,
    relay: Duration,
}

/// The probe's leaves time to approve the key where the user's agent asks, and the copy's for a
/// slow link to pass on the 2 MB ssh takes in before it.
const ANSWER_LIMITS: AnswerLimits = AnswerLimits {
    probe: Duration::from_secs(60),
    copy_progress: Duration::from_secs(180),
    relay: Duration::from_secs(30),
};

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

#[derive(Debug, thiserror::Error)]
enum RemoteFailure {
    #[error("a host's name may not start with -")]
    BadDestination,
    #[error("ssh could not run: {}", system_words(.0))]
    SshDidNotStart(io::Error),
    #[error("{0}")]
    Unreachable(String),
    #[error("this app has no build of multishell for {0}")]
    NoBuild(HostSystem),
    #[error("reading this app's build: {}", system_words(.0))]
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

/// A connection to a host's daemon and the ssh carrying it.
struct RemoteConnection {
    client: Client,
    ssh: Child,
}

impl RemoteConnection {
    async fn end(self) {
        drop(self.client);
        end_ssh(self.ssh).await;
    }
}

/// Hangs up on ssh, which has usually gone already, and reaps it. It ignores a hang-up where
/// this process was started to, as under `nohup`, so it is killed once its grace is over.
async fn end_ssh(ssh: Child) {
    let _reaped = RunningProgram::new(ssh).stop().await;
}

/// Finds this build on the host, copying it there where it is missing, then
/// connects to the host's daemon through it.
async fn connect(
    host: &RemoteHost,
    limits: &AnswerLimits,
    on_install: impl FnOnce(),
) -> Result<RemoteConnection, RemoteFailure> {
    if host.destination.starts_with('-') {
        return Err(RemoteFailure::BadDestination);
    }
    let probed = run_ssh(host, &probe_command(), limits.probe).await?;
    let probe = parse_probe(&probed.standard_output)
        .filter(|_| probed.succeeded())
        .ok_or_else(|| RemoteFailure::Unreachable(said_by(&probed)))?;
    let builds = host.builds.clone();
    let system = probe.system.clone();
    let build = on_blocking_thread(move || builds.build_for(&system))
        .await
        .map_err(|lost| RemoteFailure::BuildUnread(lost.into()))?
        .map_err(RemoteFailure::BuildUnread)?
        .ok_or(RemoteFailure::NoBuild(probe.system))?;
    if !probe.installed.contains(&build.id) {
        on_install();
        install(host, &build, limits.copy_progress).await?;
    }
    open_relay(host, &build.id, limits.relay).await
}

fn ssh_launch<'a>(host: &'a RemoteHost, arguments: &'a [String]) -> Launch<'a> {
    Launch {
        argument_zero: OsString::from("ssh"),
        ..Launch::new(&host.ssh, arguments, Path::new("/"))
    }
}

async fn run_ssh(
    host: &RemoteHost,
    command: &str,
    limit: Duration,
) -> Result<ProgramOutput, RemoteFailure> {
    let arguments = ssh_arguments(&host.destination, command);
    let (program, ssh) = CapturedProgram::start(&ssh_launch(host, &arguments))
        .map_err(RemoteFailure::SshDidNotStart)?;
    let exit = timeout(limit, exit_or_hang_up(ssh))
        .await
        .map_err(|_| {
            let seconds = limit.as_secs();
            RemoteFailure::Unreachable(format!("the host did not answer within {seconds} seconds"))
        })?
        .map_err(RemoteFailure::SshDidNotStart)?;
    Ok(program.output(exit).await)
}

/// Hangs up on an ssh whose connecting is given up on, unless released first.
struct HangUpOnDrop(Option<i32>);

impl HangUpOnDrop {
    fn release(mut self) {
        self.0 = None;
    }
}

impl Drop for HangUpOnDrop {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            hang_up_group(pid);
        }
    }
}

/// ssh's end, or its hang-up where this is dropped before it.
async fn exit_or_hang_up(ssh: Child) -> io::Result<ProgramExit> {
    let pid = ssh.pid;
    let mut exit = std::pin::pin!(wait_for_exit(ssh));
    // Made after the wait and so dropped before it, while the pid is still ssh's.
    let hang_up_on_drop = HangUpOnDrop(Some(pid));
    let exit = exit.as_mut().await;
    hang_up_on_drop.release();
    exit
}

/// What ssh or the host said of a failure, else how it ended.
fn said_by(output: &ProgramOutput) -> String {
    output
        .error_text()
        .unwrap_or_else(|| ssh_ended_with(output.exit))
}

fn ssh_ended_with(exit: ProgramExit) -> String {
    format!("ssh ended with {exit}")
}

async fn install(
    host: &RemoteHost,
    build: &Build,
    longest_without_progress: Duration,
) -> Result<(), RemoteFailure> {
    let arguments = install_arguments(&host.destination, &build.id, build.length);
    let (program, pipes, ssh) = PipedProgram::start(&ssh_launch(host, &arguments))
        .map_err(RemoteFailure::SshDidNotStart)?;
    let file = build.file.clone();
    let (pieces_sent, progress) = watch::channel(());
    let copying = on_blocking_thread(move || {
        let input = std::fs::File::from(pipes.input);
        copy_into(&file, ReportingWriter { input, pieces_sent }, pipes.output)
    });
    let exit = tokio::select! {
        exit = exit_or_hang_up(ssh) => exit,
        () = stalled(progress, longest_without_progress) => {
            let seconds = longest_without_progress.as_secs();
            return Err(RemoteFailure::InstallFailed(format!(
                "the host took nothing more for {seconds} seconds"
            )));
        }
    };
    let copied = copying.await.map_err(io::Error::from).and_then(|it| it);
    let said = program.error_text().await;
    match (exit, copied) {
        (Ok(ProgramExit::Code(0)), Ok(())) => Ok(()),
        (exit, copied) => Err(RemoteFailure::InstallFailed(said.unwrap_or_else(
            || match (exit, copied) {
                (_, Err(error)) | (Err(error), _) => system_words(&error),
                (Ok(exit), Ok(())) => ssh_ended_with(exit),
            },
        ))),
    }
}

/// Resolves once no piece has gone out for `limit`.
async fn stalled(mut progress: watch::Receiver<()>, limit: Duration) {
    while let Ok(sent) = timeout(limit, progress.changed()).await {
        if sent.is_err() {
            // The copy is over, and ssh's end is on its way.
            return tokio::time::sleep(limit).await;
        }
    }
}

struct ReportingWriter {
    input: std::fs::File,
    pieces_sent: watch::Sender<()>,
}

impl Write for ReportingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.input.write(bytes)?;
        self.pieces_sent.send_replace(());
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.input.flush()
    }
}

/// The build into ssh's input, which is then closed; its output is drained
/// so ssh never waits on a full pipe.
fn copy_into(file: &Path, mut input: ReportingWriter, output: OwnedFd) -> io::Result<()> {
    let draining = std::thread::spawn(move || {
        let mut sink = Vec::new();
        let _ended = std::fs::File::from(output).read_to_end(&mut sink);
    });
    let copied = std::fs::File::open(file).and_then(|mut build| io::copy(&mut build, &mut input));
    drop(input);
    let _drained = draining.join();
    copied.map(drop)
}

async fn open_relay(
    host: &RemoteHost,
    id: &str,
    limit: Duration,
) -> Result<RemoteConnection, RemoteFailure> {
    let arguments = ssh_arguments(&host.destination, &relay_command(id));
    let (program, pipes, ssh) = PipedProgram::start(&ssh_launch(host, &arguments))
        .map_err(RemoteFailure::SshDidNotStart)?;
    let hang_up_on_drop = HangUpOnDrop(Some(ssh.pid));
    let connecting = async {
        let mut output = pipe::Receiver::from_owned_fd(pipes.output)?;
        let input = pipe::Sender::from_owned_fd(pipes.input)?;
        skip_to_marker(&mut output).await?;
        Client::connect(tokio::io::join(output, input))
            .await
            .map_err(io::Error::other)
    };
    let connected = timeout(limit, connecting)
        .await
        .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()));
    hang_up_on_drop.release();
    match connected {
        Ok(client) => Ok(RemoteConnection { client, ssh }),
        Err(error) => {
            end_ssh(ssh).await;
            let said = program.error_text().await;
            Err(RemoteFailure::NoDaemon(
                said.unwrap_or_else(|| error.to_string()),
            ))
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

#[cfg(test)]
mod tests;
