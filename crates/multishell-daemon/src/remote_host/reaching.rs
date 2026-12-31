//! One try at a host over ssh: its build found or copied there, then a relay to its daemon.

use std::ffi::OsString;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::time::Duration;

use multishell_core::shared::system_words::system_words;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::process_group::hang_up_group;
use multishell_subprocess::program_exit::{Child, ProgramExit, wait_for_exit};
use multishell_subprocess::program_output::{CapturedProgram, PipedProgram, ProgramOutput};
use multishell_subprocess::running_program::RunningProgram;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::sync::watch;
use tokio::time::timeout;

use super::RemoteHost;
use super::build_shelf::{Build, HostSystem};
use super::ssh_commands::{
    install_arguments, parse_probe, probe_command, relay_command, ssh_arguments,
};
use crate::blocking_work::on_blocking_thread;
use crate::client::Client;
use crate::host_daemon::STDIO_MARKER;

/// Past this much before the relay's marker, what ssh prints is not a daemon.
const MOST_NOISE_BEFORE_MARKER: usize = 64 * 1024;

/// How long each step of reaching a host may go without an answer.
#[derive(Clone, Copy)]
pub(super) struct AnswerLimits {
    pub(super) probe: Duration,
    /// Between one piece of the build going out and the next, never for the whole.
    pub(super) copy_progress: Duration,
    pub(super) relay: Duration,
}

/// The probe's leaves time to approve the key where the user's agent asks, and the copy's for a
/// slow link to pass on the 2 MB ssh takes in before it.
pub(super) const ANSWER_LIMITS: AnswerLimits = AnswerLimits {
    probe: Duration::from_secs(60),
    copy_progress: Duration::from_secs(180),
    relay: Duration::from_secs(30),
};

#[derive(Debug, thiserror::Error)]
pub(super) enum RemoteFailure {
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

/// A connection to a host's daemon and the ssh carrying it.
pub(super) struct RemoteConnection {
    pub(super) client: Client,
    ssh: Child,
}

impl RemoteConnection {
    pub(super) async fn end(self) {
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
pub(super) async fn connect(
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

pub(super) async fn install(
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
    // Another process may hold ssh's end of the pipe, and a write to it then never fails.
    let copied = match timeout(longest_without_progress, copying).await {
        Ok(copied) => copied.map_err(io::Error::from).and_then(|it| it),
        Err(_) => Err(io::ErrorKind::TimedOut.into()),
    };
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

/// The build into ssh's input, which is then closed; its output is drained so ssh never waits on
/// a full pipe, and not waited for, as another process may hold that open past ssh's end.
fn copy_into(file: &Path, mut input: ReportingWriter, output: OwnedFd) -> io::Result<()> {
    std::thread::spawn(move || io::copy(&mut std::fs::File::from(output), &mut io::sink()));
    let copied = std::fs::File::open(file).and_then(|mut build| io::copy(&mut build, &mut input));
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
