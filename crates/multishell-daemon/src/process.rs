//! Programs started in a session of their own: a session's, with the pty as its
//! terminal, or one run to its end such as git. Exits awaited without a thread.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::process::{CommandExt as _, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap, ProcessSession};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, waitid};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;

use crate::inherited_shell_state::inherited_shell_state;
use crate::protocol::SessionExit;
use crate::resource_usage::ExitWatch;
use crate::work_recording::{RunUnderWay, begin_run};

/// zsh has been macOS's shell for new accounts since Catalina.
#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
/// The shell nearly every distribution gives a new account.
#[cfg(target_os = "linux")]
const DEFAULT_SHELL: &str = "/bin/bash";

/// What a session's program is started as. Arguments are text, or bytes
/// where a path that is not UTF-8 must reach the program whole.
pub(crate) struct Launch<'a, Argument = String> {
    pub(crate) program: &'a Path,
    /// What the program sees as its name: `-zsh` makes zsh a login shell.
    pub(crate) argument_zero: OsString,
    pub(crate) arguments: &'a [Argument],
    pub(crate) directory: &'a Path,
    /// Laid over the daemon's own environment, adding or replacing.
    pub(crate) environment: &'a [(String, String)],
    /// Names taken out of the daemon's own environment, unless `environment` sets them.
    pub(crate) removed: &'a [&'a str],
}

impl<'a, Argument> Launch<'a, Argument> {
    /// No program is given what the shell that launched the daemon kept.
    fn environment_changes(&self) -> Vec<(&'a str, Option<&'a str>)> {
        let inherited = inherited_shell_state().iter().map(String::as_str);
        let removed: Vec<&str> = self.removed.iter().copied().chain(inherited).collect();
        environment_changes(self.environment, &removed)
    }
}

/// The user's login shell: `$SHELL` where it names one, else the platform's.
pub(crate) fn login_shell(shell_variable: Option<&OsStr>) -> PathBuf {
    shell_variable
        .filter(|shell| !shell.is_empty())
        .map_or_else(|| PathBuf::from(DEFAULT_SHELL), PathBuf::from)
}

/// How long a program's output may keep coming after it exits: past this, a
/// background job it started holds the pipe, and what it says is dropped.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);

/// A started program, reaped once `wait_for_exit` has its exit. Dropped
/// unawaited, tokio reaps it when it ends.
pub(crate) struct Child {
    pub(crate) pid: i32,
    handle: Box<dyn ChildWrapper>,
    /// Its run as the debug tools record it, which ends as this is dropped.
    run: Option<RunUnderWay>,
}

impl Child {
    fn new(handle: Box<dyn ChildWrapper>) -> io::Result<Child> {
        let pid = handle
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .ok_or_else(|| io::Error::other("the program was reaped as it started"))?;
        Ok(Child {
            pid,
            handle,
            run: None,
        })
    }
}

/// What a program run to its end wrote, and how it ended.
#[derive(Debug)]
pub(crate) struct ProgramOutput {
    pub(crate) exit: SessionExit,
    pub(crate) standard_output: Vec<u8>,
    pub(crate) standard_error: Vec<u8>,
}

impl ProgramOutput {
    pub(crate) fn succeeded(&self) -> bool {
        self.exit == SessionExit::Code(0)
    }
}

/// The replica is the new session's controlling terminal and its program's
/// standard streams; pty-process calls setsid and TIOCSCTTY in the child.
pub(crate) fn spawn_in_pty(launch: &Launch<'_>, replica: pty_process::Pts) -> io::Result<Child> {
    let mut command = pty_process::Command::new(launch.program)
        .arg0(&launch.argument_zero)
        .args(launch.arguments)
        .current_dir(launch.directory);
    for (name, value) in launch.environment_changes() {
        command = match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let handle = command.spawn(replica).map_err(pty_error)?;
    Child::new(Box::new(handle))
}

pub(crate) fn pty_error(error: pty_process::Error) -> io::Error {
    match error {
        pty_process::Error::Io(error) => error,
        pty_process::Error::Rustix(errno) => errno.into(),
        other => io::Error::other(other.to_string()),
    }
}

/// Runs a program with no terminal and nothing to read, in a session of its
/// own, and collects its output until it exits.
pub(crate) async fn run_to_end(
    launch: &Launch<'_, impl AsRef<OsStr>>,
) -> io::Result<ProgramOutput> {
    let (program, child) = CapturedProgram::start(launch)?;
    let exit = wait_for_exit(child).await?;
    Ok(program.output(exit).await)
}

type PieceReader = Box<dyn FnMut(&[u8]) + Send>;

/// Where a program's standard output goes as it comes.
pub(crate) enum OutputTo {
    /// Its first bytes, up to so many.
    Memory(usize),
    /// Every piece of it, none kept here.
    Reader(PieceReader),
}

/// A program's output, read as it comes, so the caller can stop its group
/// before it ends.
pub(crate) struct CapturedProgram {
    standard_output: PipeReader,
    standard_error: PipeReader,
}

impl CapturedProgram {
    pub(crate) fn start(
        launch: &Launch<'_, impl AsRef<OsStr>>,
    ) -> io::Result<(CapturedProgram, Child)> {
        CapturedProgram::start_to(launch, OutputTo::Memory(usize::MAX), usize::MAX)
    }

    /// Reads both streams to their ends whatever is kept of them, so the program
    /// is never held up writing.
    pub(crate) fn start_to(
        launch: &Launch<'_, impl AsRef<OsStr>>,
        output: OutputTo,
        errors_kept: usize,
    ) -> io::Result<(CapturedProgram, Child)> {
        let mut child = spawn_detached(launch, Stdio::null(), Stdio::piped(), Stdio::piped())?;
        let standard_output = child.handle.stdout().take();
        let program = CapturedProgram {
            standard_output: match output {
                OutputTo::Memory(kept) => PipeReader::start(standard_output, kept),
                OutputTo::Reader(take) => PipeReader::giving(standard_output, Arc::default(), take),
            },
            standard_error: PipeReader::start(child.handle.stderr().take(), errors_kept),
        };
        Ok((program, child))
    }

    /// What it wrote, once it has exited.
    pub(crate) async fn output(self, exit: SessionExit) -> ProgramOutput {
        let (standard_output, standard_error) = tokio::join!(
            self.standard_output.collected(),
            self.standard_error.collected()
        );
        ProgramOutput {
            exit,
            standard_output,
            standard_error,
        }
    }
}

/// A program whose standard output the caller reads as it comes, so it can
/// stop the group once it has read enough; its standard error is kept.
pub(crate) struct StreamedProgram {
    pub(crate) standard_output: Option<tokio::process::ChildStdout>,
    standard_error: PipeReader,
}

impl StreamedProgram {
    pub(crate) fn start(
        launch: &Launch<'_, impl AsRef<OsStr>>,
    ) -> io::Result<(StreamedProgram, Child)> {
        let mut child = spawn_detached(launch, Stdio::null(), Stdio::piped(), Stdio::piped())?;
        let program = StreamedProgram {
            standard_output: child.handle.stdout().take(),
            standard_error: PipeReader::start(child.handle.stderr().take(), usize::MAX),
        };
        Ok((program, child))
    }

    /// What it wrote to its standard error, once it has exited.
    pub(crate) async fn standard_error(self) -> Vec<u8> {
        self.standard_error.collected().await
    }
}

/// A program talked to over its standard input and output, as ssh is; what it
/// says on its standard error is kept for when it fails.
pub(crate) struct PipedProgram {
    standard_error: PipeReader,
}

/// The ends the caller keeps: what the program reads, and what it writes.
pub(crate) struct ProgramPipes {
    pub(crate) input: OwnedFd,
    pub(crate) output: OwnedFd,
}

impl PipedProgram {
    pub(crate) fn start(launch: &Launch<'_>) -> io::Result<(PipedProgram, ProgramPipes, Child)> {
        let (input_reader, input_writer) = io::pipe()?;
        let (output_reader, output_writer) = io::pipe()?;
        let mut child = spawn_detached(
            launch,
            Stdio::from(input_reader),
            Stdio::from(output_writer),
            Stdio::piped(),
        )?;
        let program = PipedProgram {
            standard_error: PipeReader::start(child.handle.stderr().take(), usize::MAX),
        };
        let pipes = ProgramPipes {
            input: OwnedFd::from(input_writer),
            output: OwnedFd::from(output_reader),
        };
        Ok((program, pipes, child))
    }

    /// What it wrote to its standard error, once it has exited.
    pub(crate) async fn standard_error(self) -> Vec<u8> {
        self.standard_error.collected().await
    }
}

/// A program that outlives the caller, in a session of its own, writing to
/// `log`. std's spawn, as the caller has no runtime and exits first.
pub(crate) fn spawn_unattended(launch: &Launch<'_>, log: &OwnedFd) -> io::Result<()> {
    let mut command = std::process::Command::new(launch.program);
    command
        .arg0(&launch.argument_zero)
        .args(launch.arguments)
        .current_dir(launch.directory)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?);
    for (name, value) in launch.environment_changes() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    wrapped.wrap(process_wrap::std::ProcessSession);
    wrapped.spawn()?;
    Ok(())
}

/// A program given no pipes, as one that stays open would hold them, and whose
/// output no one reads.
pub(crate) fn spawn_without_pipes(launch: &Launch<'_, impl AsRef<OsStr>>) -> io::Result<Child> {
    spawn_detached(launch, Stdio::null(), Stdio::null(), Stdio::null())
}

/// The command, and with it the child's ends of the pipes, is dropped before
/// this returns, or the reads never end.
fn spawn_detached(
    launch: &Launch<'_, impl AsRef<OsStr>>,
    input: Stdio,
    output: Stdio,
    errors: Stdio,
) -> io::Result<Child> {
    let mut command = tokio::process::Command::new(launch.program);
    command
        .arg0(&launch.argument_zero)
        .args(launch.arguments)
        .current_dir(launch.directory)
        .stdin(input)
        .stdout(output)
        .stderr(errors);
    for (name, value) in launch.environment_changes() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    let run = begin_run(launch.program, launch.arguments, launch.directory);
    Ok(Child {
        run,
        ..Child::new(wrapped.spawn()?)?
    })
}

/// One pipe read on a task until it closes, what comes once collected or dropped
/// thrown away: closed early, it kills with SIGPIPE a server left running.
struct PipeReader {
    bytes: Arc<Mutex<Vec<u8>>>,
    program_exited: oneshot::Sender<()>,
    all_taken: oneshot::Receiver<()>,
}

impl PipeReader {
    /// `None`, for a stream that was not piped, reads as nothing written.
    fn start(reader: Option<impl AsyncRead + Unpin + Send + 'static>, kept: usize) -> PipeReader {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        PipeReader::giving(reader, bytes, move |piece| {
            let mut bytes = sink.lock().unwrap_or_else(PoisonError::into_inner);
            let room = kept.saturating_sub(bytes.len());
            bytes.extend_from_slice(&piece[..piece.len().min(room)]);
        })
    }

    fn giving(
        reader: Option<impl AsyncRead + Unpin + Send + 'static>,
        bytes: Arc<Mutex<Vec<u8>>>,
        take: impl FnMut(&[u8]) + Send + 'static,
    ) -> PipeReader {
        let (program_exited, exit_heard) = oneshot::channel();
        let (say_all_taken, all_taken) = oneshot::channel();
        tokio::spawn(async move {
            let Some(mut reader) = reader else {
                return;
            };
            let taking_ends = async {
                if exit_heard.await.is_ok() {
                    tokio::time::sleep(OUTPUT_GRACE_AFTER_EXIT).await;
                }
            };
            tokio::select! {
                () = read_into(&mut reader, take) => return,
                () = taking_ends => {}
            }
            let _ = say_all_taken.send(());
            read_into(reader, |_| {}).await;
        });
        PipeReader {
            bytes,
            program_exited,
            all_taken,
        }
    }

    async fn collected(self) -> Vec<u8> {
        let _ = self.program_exited.send(());
        // An error is the pipe closed, so all was taken.
        let _ = self.all_taken.await;
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

async fn read_into(mut reader: impl AsyncRead + Unpin, mut take: impl FnMut(&[u8])) {
    let mut chunk = [0; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => return,
            Ok(count) => take(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Resolves once the program has exited, with how it ended, reaping it.
pub(crate) async fn wait_for_exit(mut child: Child) -> io::Result<SessionExit> {
    if let Some(run) = &mut child.run {
        let mut watch = ExitWatch::new(child.pid);
        if let Ok(()) = until_exited_unreaped(child.pid, &mut watch).await {
            run.exit_usage = watch.usage();
        }
    }
    Ok(session_exit(child.handle.wait().await?))
}

/// The kernel forgets what a program used once it is reaped, which tokio does
/// as it answers a wait. Most runs end between two looks at the process table.
async fn until_exited_unreaped(pid: i32, watch: &mut ExitWatch) -> io::Result<()> {
    let pid = process_id(pid).ok_or(io::ErrorKind::InvalidInput)?;
    let looking = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    // Listened for before the first look, or an exit between the two is missed.
    let mut child_exits = signal(SignalKind::child())?;
    while waitid(WaitId::Pid(pid), looking)?.is_none() {
        tokio::select! {
            _ = child_exits.recv() => {}
            () = watch.look_while_it_runs() => {}
        }
    }
    Ok(())
}

fn session_exit(status: ExitStatus) -> SessionExit {
    match (status.signal(), status.code()) {
        (Some(signal), _) => SessionExit::Signal(signal),
        (None, Some(code)) => SessionExit::Code(code),
        (None, None) => SessionExit::Code(-1),
    }
}

/// A program that ignores its hang-up is killed after this.
pub(crate) const KILL_AFTER_HANG_UP: Duration = Duration::from_secs(3);

/// Hangs up on the program's group, then kills it after the grace even where
/// the program itself ended sooner. Docs/design/hooks.md says why.
pub(crate) async fn stop_group(
    pid: i32,
    exit: &mut (impl Future<Output = io::Result<SessionExit>> + Unpin),
) -> io::Result<SessionExit> {
    hang_up(pid);
    let hung_up_at = tokio::time::Instant::now();
    if let Ok(exit) = tokio::time::timeout(KILL_AFTER_HANG_UP, &mut *exit).await {
        tokio::spawn(async move {
            tokio::time::sleep_until(hung_up_at + KILL_AFTER_HANG_UP).await;
            // A child trapping the hang-up outlives the leader. A live pid now is
            // a stranger's, since the leader is reaped, so its group is left be.
            if !is_taken(pid) {
                kill(pid);
            }
        });
        return exit;
    }
    kill(pid);
    exit.await
}

/// `None` for zero and below, which name process groups rather than a process.
fn process_id(pid: i32) -> Option<Pid> {
    if pid <= 0 {
        return None;
    }
    Pid::from_raw(pid)
}

pub(crate) fn is_taken(pid: i32) -> bool {
    let Some(pid) = process_id(pid) else {
        return false;
    };
    matches!(
        rustix::process::test_kill_process(pid),
        Ok(()) | Err(rustix::io::Errno::PERM)
    )
}

/// Hangs up on the program's process group, as closing a terminal window does.
pub(crate) fn hang_up(pid: i32) {
    signal_group(pid, Signal::HUP);
}

/// For a program that outlives its hang-up.
pub(crate) fn kill(pid: i32) {
    signal_group(pid, Signal::KILL);
}

/// The group is the session's own: its leader is our unreaped child, so the
/// id cannot have been reused.
fn signal_group(pid: i32, signal: Signal) {
    if let Some(group) = process_id(pid) {
        let _gone = rustix::process::kill_process_group(group, signal);
    }
}

/// Each name the launch sets, with its last value, then each it takes out
/// and does not set.
fn environment_changes<'a>(
    overrides: &'a [(String, String)],
    removed: &[&'a str],
) -> Vec<(&'a str, Option<&'a str>)> {
    let last_overrides = overrides
        .iter()
        .enumerate()
        .filter(|(index, (key, _))| !overrides[index + 1..].iter().any(|(later, _)| later == key))
        .map(|(_, (key, value))| (key.as_str(), Some(value.as_str())));
    let removals = removed
        .iter()
        .filter(|name| !overrides.iter().any(|(key, _)| key == *name))
        .map(|name| (*name, None));
    last_overrides.chain(removals).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_overridden_twice_takes_its_last_value() {
        let overrides = [
            ("MULTISHELL_PROBE".to_owned(), "first".to_owned()),
            ("MULTISHELL_PROBE".to_owned(), "last".to_owned()),
        ];
        assert_eq!(
            environment_changes(&overrides, &[]),
            [("MULTISHELL_PROBE", Some("last"))]
        );
    }

    #[test]
    fn a_removed_variable_is_left_out_unless_the_launch_sets_it() {
        assert_eq!(environment_changes(&[], &["PATH"]), [("PATH", None)]);
        let set = [("PATH".to_owned(), "/x".to_owned())];
        assert_eq!(environment_changes(&set, &["PATH"]), [("PATH", Some("/x"))]);
    }

    #[test]
    fn the_shell_variable_names_the_login_shell_unless_it_is_empty() {
        assert_eq!(
            login_shell(Some(OsStr::new("/usr/bin/fish"))),
            Path::new("/usr/bin/fish")
        );
        assert_eq!(login_shell(Some(OsStr::new(""))), Path::new(DEFAULT_SHELL));
        assert_eq!(login_shell(None), Path::new(DEFAULT_SHELL));
    }

    #[test]
    fn a_pid_of_zero_or_below_names_no_running_process() {
        for pid in [0, -1, -2] {
            assert!(!is_taken(pid), "pid {pid}");
        }
    }

    #[tokio::test]
    async fn a_recorded_program_still_gives_its_output_and_how_it_ended() {
        let _recording = crate::work_recording::Recording::start();
        let launch = Launch {
            program: Path::new("/bin/sh"),
            argument_zero: "sh".into(),
            arguments: &["-c", "printf out; exit 3"],
            directory: Path::new("/"),
            environment: &[],
            removed: &[],
        };
        let (program, mut child) = CapturedProgram::start(&launch).unwrap();
        child.run = begin_run(Path::new("git"), &["status"], Path::new("/"));
        assert!(child.run.is_some());

        let exit = wait_for_exit(child).await.unwrap();

        assert_eq!(exit, SessionExit::Code(3));
        assert_eq!(program.output(exit).await.standard_output, b"out");
    }

    #[tokio::test]
    async fn a_piped_program_let_go_of_still_has_its_errors_read() {
        let scratch = multishell_test_support::scratch::scratch_dir("piped");
        let finished = scratch.path().join("finished");
        let arguments = vec![
            "-c".to_owned(),
            format!("sleep 0.3; echo late >&2; : > '{}'", finished.display()),
        ];
        let launch = Launch {
            program: Path::new("/bin/sh"),
            argument_zero: "sh".into(),
            arguments: &arguments,
            directory: scratch.path(),
            environment: &[],
            removed: &[],
        };
        let (program, _pipes, child) = PipedProgram::start(&launch).unwrap();

        drop(program);
        let exit = wait_for_exit(child).await.unwrap();

        assert_eq!(exit, SessionExit::Code(0));
        assert!(finished.exists());
    }
}
