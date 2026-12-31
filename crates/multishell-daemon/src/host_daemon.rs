//! A host's long-lived daemon, whose sessions outlive any app connection, and the `--stdio` relay
//! ssh runs to it. See docs/develop/daemon/remote-hosts.md.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use multishell_core::process_log::{log_error, log_line};
use multishell_subprocess::launch::{Launch, spawn_unattended};

use crate::connection::{AppPlace, StallLimited, serve};
use crate::daemon::{Daemon, DaemonSetup};
use crate::helper_link;
use crate::helper_socket::{SocketFailure, connected_stream, listen_claimed};
use crate::other_builds::other_builds_beside;
use crate::program_images::accept_program_pngs;
use crate::state_paths::{HELPER_NAME, StatePaths};
use multishell_subprocess::open_file_limit::raise_open_file_limit;

mod forwarded_agent;
mod unused_builds;

use forwarded_agent::AGENT_VARIABLE;
use unused_builds::{IN_USE_TOUCH_EVERY, UNUSED_FOR};

/// Beside the build, in a folder only its user enters. A later build's daemon finds this one's
/// shells by the name: docs/develop/daemon/other-builds.md.
const SOCKET_NAME: &str = "daemon.sock";
/// Apart from the account's, which an app on the same machine takes a second copy of itself by.
const HELPER_SOCKET_NAME: &str = "helper.sock";
const LOG_NAME: &str = "daemon.log";
const INTEGRATION_FOLDER_NAME: &str = "shell-integration";
/// With no app connected and no program running, the daemon ends after this.
pub const IDLE_EXIT: Duration = Duration::from_secs(10 * 60);
/// The daemon lives as long as its shells, so it wakes seldom.
const LONGEST_BETWEEN_IDLE_CHECKS: Duration = Duration::from_secs(60);
const WAIT_AFTER_FAILED_ACCEPT: Duration = Duration::from_secs(1);
/// How long a relay waits for the daemon it started to listen.
const START_WAIT: Duration = Duration::from_secs(10);
const START_POLL: Duration = Duration::from_millis(50);
/// What the app has ssh run on a host, and with `STDIO_FLAG` the relay to it.
pub const SERVE_COMMAND: &str = "daemon";
pub const STDIO_FLAG: &str = "stdio";
const RELAY_BUFFER_LENGTH: usize = 64 * 1024;
/// An app that takes no byte for this long is behind a half-open ssh link, and
/// its attaches would hold their sessions' output for every other app.
const STALLED_CONNECTION: Duration = Duration::from_secs(30);
/// The relay's first output, so the app can read past what a startup file on
/// the host printed before it.
pub(crate) const STDIO_MARKER: &[u8] = b"\n--multishell-daemon-stdio--\n";

#[derive(Debug, thiserror::Error)]
pub enum HostDaemonError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Socket(#[from] SocketFailure),
    #[error("{0} is in no folder")]
    NoFolder(PathBuf),
    #[error("the daemon did not start listening; {0} may say why")]
    NotListening(PathBuf),
}

/// Where a build's daemon keeps its socket, log and shell startup files: the
/// folder the build sits in.
#[derive(Clone, Debug)]
struct BuildFolder(PathBuf);

impl BuildFolder {
    fn of(executable: &Path) -> Result<BuildFolder, HostDaemonError> {
        executable
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .map(|folder| BuildFolder(folder.to_path_buf()))
            .ok_or_else(|| HostDaemonError::NoFolder(executable.to_path_buf()))
    }

    fn socket(&self) -> PathBuf {
        daemon_socket_in(&self.0)
    }

    fn helper_socket(&self) -> PathBuf {
        self.0.join(HELPER_SOCKET_NAME)
    }

    fn log(&self) -> PathBuf {
        self.0.join(LOG_NAME)
    }

    fn integration(&self) -> PathBuf {
        self.0.join(INTEGRATION_FOLDER_NAME)
    }
}

/// Where the build in `folder` takes an app's connections.
pub(crate) fn daemon_socket_in(folder: &Path) -> PathBuf {
    folder.join(SOCKET_NAME)
}

/// Serves until it has been idle for `idle_exit`; refused where another
/// daemon of this build already serves.
pub fn serve_host(executable: &Path, idle_exit: Duration) -> Result<(), HostDaemonError> {
    accept_program_pngs();
    let folder = BuildFolder::of(executable)?;
    raise_open_file_limit();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .thread_name("multishell-host-daemon")
        .enable_all()
        .build()?;
    let account = StatePaths::for_this_build();
    let setup = setup_of(&folder, executable, account.as_ref());
    if let Some(account) = &account {
        helper_link::point_links_no_app_has(account, executable);
    }
    runtime.block_on(serve_until_idle(&folder, &setup, idle_exit))
}

fn setup_of(folder: &BuildFolder, executable: &Path, account: Option<&StatePaths>) -> DaemonSetup {
    DaemonSetup {
        socket: Some(folder.helper_socket()),
        helper: Some(executable.to_path_buf()),
        integration_folder: Some(folder.integration()),
        drops_directory: account.map(StatePaths::drops_directory),
        finds_tools_through_login_shell: true,
        build_folder: Some(folder.0.clone()),
    }
}

async fn serve_until_idle(
    folder: &BuildFolder,
    setup: &DaemonSetup,
    idle_exit: Duration,
) -> Result<(), HostDaemonError> {
    let socket = folder.socket();
    let (listener, claim) = listen_claimed(&socket)?;
    let (daemon, _told_in_the_log) = Daemon::start(setup)?;
    for removed in unused_builds::remove_unused_builds(&folder.0, SystemTime::now(), UNUSED_FOR) {
        log_line(format!(
            "removed {}, which no app has used for a month",
            removed.display()
        ));
    }
    let mut marked_at: Option<Instant> = None;
    let connections = Arc::new(AtomicUsize::new(0));
    let check_every = (idle_exit / 4).min(LONGEST_BETWEEN_IDLE_CHECKS);
    let mut idle_since = Some(Instant::now());
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else {
                    tokio::time::sleep(WAIT_AFTER_FAILED_ACCEPT).await;
                    continue;
                };
                connections.fetch_add(1, Ordering::SeqCst);
                let (daemon, connections) = (daemon.clone(), connections.clone());
                tokio::spawn(async move {
                    let stream = StallLimited::new(stream, STALLED_CONNECTION);
                    if let Err(error) = serve(stream, daemon, AppPlace::AcrossSsh).await {
                        log_error("serving an app", &error);
                    }
                    connections.fetch_sub(1, Ordering::SeqCst);
                });
            }
            () = daemon.until_shut_down() => break,
            () = tokio::time::sleep(check_every) => {}
        }
        if marked_at.is_none_or(|at| at.elapsed() >= IN_USE_TOUCH_EVERY) {
            let _unmarked = unused_builds::mark_used(&folder.0);
            marked_at = Some(Instant::now());
        }
        let is_idle =
            connections.load(Ordering::SeqCst) == 0 && !daemon.sessions.has_running_program();
        match (is_idle, idle_since) {
            (false, _) => idle_since = None,
            (true, None) => idle_since = Some(Instant::now()),
            (true, Some(since)) if since.elapsed() >= idle_exit => break,
            (true, Some(_)) => {}
        }
    }
    daemon.shut_down().await;
    let _gone_already = std::fs::remove_file(&socket);
    drop(claim);
    Ok(())
}

/// The helper's socket of the daemon serving from `executable`'s folder; `None` for an app's
/// helper, whose folder has none.
pub fn helper_socket_beside(executable: &Path) -> Option<PathBuf> {
    let build = std::fs::canonicalize(executable).ok()?;
    let socket = BuildFolder::of(&build).ok()?.helper_socket();
    socket.exists().then_some(socket)
}

/// Relays standard input to the build's daemon and its answers to standard
/// output until either side ends, starting the daemon where none listens.
pub fn relay_standard_streams(executable: &Path) -> Result<(), HostDaemonError> {
    let folder = BuildFolder::of(executable)?;
    let _unmarked = unused_builds::mark_used(&folder.0);
    let agent = std::env::var_os(AGENT_VARIABLE);
    let agent_link =
        forwarded_agent::link_to(agent.as_deref(), &folder.0).unwrap_or_else(|error| {
            log_error("linking the forwarded ssh agent", &error);
            None
        });
    for other in other_builds_beside(&folder.0) {
        if unused_builds::has_running_daemon(&other)
            && let Err(error) = forwarded_agent::link_to(agent.as_deref(), &other)
        {
            log_error("linking the forwarded ssh agent for another build", &error);
        }
    }
    let socket = folder.socket();
    let stream = match connected_stream(&socket) {
        Ok(stream) => stream,
        Err(_) => {
            start_daemon(executable, &folder, agent_link.as_deref())?;
            connect_within(&socket, START_WAIT)
                .ok_or_else(|| HostDaemonError::NotListening(folder.log()))?
        }
    };
    let input = std::fs::File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let output = std::fs::File::from(io::stdout().as_fd().try_clone_to_owned()?);
    relay(stream, input, output)?;
    Ok(())
}

/// In a session of its own, so it outlives the relay and the ssh connection.
fn start_daemon(
    executable: &Path,
    folder: &BuildFolder,
    agent_link: Option<&Path>,
) -> Result<(), HostDaemonError> {
    let log = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(folder.log())?;
    let arguments = [SERVE_COMMAND.to_owned()];
    let agent = agent_link.and_then(Path::to_str).map(str::to_owned);
    let environment = agent.map(|link| (AGENT_VARIABLE.to_owned(), link));
    let launch = Launch {
        argument_zero: HELPER_NAME.into(),
        environment: environment.as_slice(),
        ..Launch::new(executable, &arguments, &folder.0)
    };
    spawn_unattended(&launch, &OwnedFd::from(log))?;
    Ok(())
}

fn connect_within(socket: &Path, wait: Duration) -> Option<UnixStream> {
    let started = Instant::now();
    loop {
        if let Ok(stream) = connected_stream(socket) {
            return Some(stream);
        }
        if started.elapsed() >= wait {
            return None;
        }
        std::thread::sleep(START_POLL);
    }
}

/// Unbuffered both ways: a frame held in a buffer would wait for the next.
fn relay(
    stream: UnixStream,
    mut input: std::fs::File,
    mut output: std::fs::File,
) -> io::Result<()> {
    let mut to_daemon = stream.try_clone()?;
    let mut from_daemon = stream;
    output.write_all(STDIO_MARKER)?;
    std::thread::Builder::new()
        .name("relay to daemon".to_owned())
        .spawn(move || {
            let _ended = pass_on(&mut input, &mut to_daemon);
            let _closed_already = to_daemon.shutdown(std::net::Shutdown::Write);
        })?;
    // Ends when the daemon hangs up, or when ssh's side of standard output has.
    let _ended = pass_on(&mut from_daemon, &mut output);
    Ok(())
}

/// Plain reads and writes. On Linux `io::copy` splices, and a splice waiting
/// on an empty pipe holds the pipe's lock, so ssh's write into it never lands.
fn pass_on(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = vec![0; RELAY_BUFFER_LENGTH];
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        to.write_all(buffer.get(..read).unwrap_or_default())?;
    }
}

#[cfg(test)]
mod tests;
