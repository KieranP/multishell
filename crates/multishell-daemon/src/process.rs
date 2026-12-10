//! Programs started in a session of their own: a session's, with the pty as its
//! terminal, or one run to its end such as git. Exits awaited without a thread.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::ffi::{CStr, CString, OsStr, OsString};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::unix::AsyncFd;

#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "macos")]
use macos as sys;

use crate::helper_socket::set_nonblocking;
use crate::protocol::SessionExit;

/// What a session's program is started as.
pub(crate) struct Launch<'a> {
    pub(crate) program: &'a Path,
    /// What the program sees as its name: `-zsh` makes zsh a login shell.
    pub(crate) argument_zero: OsString,
    pub(crate) arguments: &'a [String],
    pub(crate) directory: &'a Path,
    /// Laid over the daemon's own environment, adding or replacing.
    pub(crate) environment: &'a [(String, String)],
    /// Names taken out of the daemon's own environment, unless `environment` sets them.
    pub(crate) removed: &'a [&'a str],
}

/// The user's login shell: `$SHELL` where it names one, else the platform's.
pub(crate) fn login_shell(shell_variable: Option<&OsStr>) -> PathBuf {
    shell_variable
        .filter(|shell| !shell.is_empty())
        .map_or_else(|| PathBuf::from(sys::DEFAULT_SHELL), PathBuf::from)
}

/// How long a program's output may keep coming after it exits: past this, a
/// background job it started holds the pipe, and what came is what it wrote.
const OUTPUT_GRACE_AFTER_EXIT: Duration = Duration::from_millis(250);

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

/// By posix_spawn, as std's `setsid` would fork the app; macOS forks once
/// regardless, as `sys` says. The replica is the new session's terminal.
pub(crate) fn spawn_in_pty(launch: &Launch<'_>, replica_path: &CStr) -> io::Result<i32> {
    let strings = LaunchStrings::new(launch)?;
    let attributes = Attributes::new(sys::SPAWN_FLAGS)?;
    let mut actions = FileActions::new()?;
    actions.open(0, replica_path, libc::O_RDWR)?;
    actions.dup2(0, 1)?;
    actions.dup2(0, 2)?;
    actions.chdir(&strings.directory)?;
    sys::spawn_in_new_session(&strings.spawn(&actions, &attributes), replica_path)
}

/// Runs a program with no terminal and nothing to read, in a session of its
/// own, and collects its output until it exits.
pub(crate) async fn run_to_end(launch: &Launch<'_>) -> io::Result<ProgramOutput> {
    let program = CapturedProgram::start(launch)?;
    let exit = wait_for_exit(program.pid).await?;
    Ok(program.output(exit).await)
}

/// A program started with its output read as it comes, so the caller can
/// stop its group before it ends.
pub(crate) struct CapturedProgram {
    pub(crate) pid: i32,
    standard_output: PipeReader,
    standard_error: PipeReader,
}

impl CapturedProgram {
    pub(crate) fn start(launch: &Launch<'_>) -> io::Result<CapturedProgram> {
        CapturedProgram::start_keeping(launch, usize::MAX)
    }

    /// Keeps at most `kept` bytes of each stream, reading on past them so the
    /// program is never held up writing.
    pub(crate) fn start_keeping(launch: &Launch<'_>, kept: usize) -> io::Result<CapturedProgram> {
        let (output_reader, output_writer) = sys::close_on_exec_pipe()?;
        let (error_reader, error_writer) = sys::close_on_exec_pipe()?;
        let pid = spawn_detached(launch, None, &output_writer, &error_writer)?;
        // Only the child's copies may stay open, or the reads never end.
        drop((output_writer, error_writer));
        Ok(CapturedProgram {
            pid,
            standard_output: PipeReader::start(output_reader, kept)?,
            standard_error: PipeReader::start(error_reader, kept)?,
        })
    }

    /// What it wrote, once it has exited.
    pub(crate) async fn output(mut self, exit: SessionExit) -> ProgramOutput {
        ProgramOutput {
            exit,
            standard_output: self.standard_output.collected().await,
            standard_error: self.standard_error.collected().await,
        }
    }
}

/// A program talked to over its standard input and output, as ssh is; what it
/// says on its standard error is kept for when it fails.
pub(crate) struct PipedProgram {
    pub(crate) pid: i32,
    standard_error: PipeReader,
}

/// The ends the caller keeps: what the program reads, and what it writes.
pub(crate) struct ProgramPipes {
    pub(crate) input: OwnedFd,
    pub(crate) output: OwnedFd,
}

impl PipedProgram {
    pub(crate) fn start(launch: &Launch<'_>) -> io::Result<(PipedProgram, ProgramPipes)> {
        let (input_reader, input_writer) = sys::close_on_exec_pipe()?;
        let (output_reader, output_writer) = sys::close_on_exec_pipe()?;
        let (error_reader, error_writer) = sys::close_on_exec_pipe()?;
        let pid = spawn_detached(launch, Some(&input_reader), &output_writer, &error_writer)?;
        drop((input_reader, output_writer, error_writer));
        let program = PipedProgram {
            pid,
            standard_error: PipeReader::start(error_reader, usize::MAX)?,
        };
        let pipes = ProgramPipes {
            input: input_writer,
            output: output_reader,
        };
        Ok((program, pipes))
    }

    /// What it wrote to its standard error, once it has exited.
    pub(crate) async fn standard_error(mut self) -> Vec<u8> {
        self.standard_error.collected().await
    }
}

/// Starts a program that outlives the caller, in a session of its own, with
/// nothing to read and its output and errors written to `log`.
pub(crate) fn spawn_unattended(launch: &Launch<'_>, log: &OwnedFd) -> io::Result<i32> {
    spawn_detached(launch, None, log, log)
}

/// Apart from `CapturedProgram::start`, as the spawn's pointers may not cross
/// an await. `None` for `input` gives the program nothing to read.
fn spawn_detached(
    launch: &Launch<'_>,
    input: Option<&OwnedFd>,
    output: &OwnedFd,
    errors: &OwnedFd,
) -> io::Result<i32> {
    let strings = LaunchStrings::new(launch)?;
    let attributes = Attributes::new(sys::DETACHED_SPAWN_FLAGS)?;
    let mut actions = FileActions::new()?;
    match input {
        Some(input) => actions.dup2(input.as_raw_fd(), 0)?,
        None => actions.open(0, c"/dev/null", libc::O_RDONLY)?,
    }
    actions.dup2(output.as_raw_fd(), 1)?;
    actions.dup2(errors.as_raw_fd(), 2)?;
    actions.chdir(&strings.directory)?;
    let mut pid = 0;
    check(strings.spawn(&actions, &attributes).run(&mut pid))?;
    Ok(pid)
}

/// One pipe read to its end on a thread, which a background job holding the
/// pipe open leaves running after the program has gone.
/// Reads until the pipe closes or it is collected: its end then closes, so a
/// child left holding the pipe writes to no one.
struct PipeReader {
    bytes: Arc<Mutex<Vec<u8>>>,
    reading: tokio::task::JoinHandle<()>,
}

impl PipeReader {
    fn start(reader: OwnedFd, kept: usize) -> io::Result<PipeReader> {
        set_nonblocking(reader.as_fd());
        // SAFETY: the reader is owned here and moves into the AsyncFd whole.
        let reader = unsafe { AsyncFd::register(reader) }?;
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&bytes);
        let reading = tokio::spawn(async move { read_into(reader, &sink, kept).await });
        Ok(PipeReader { bytes, reading })
    }

    async fn collected(&mut self) -> Vec<u8> {
        let _ = tokio::time::timeout(OUTPUT_GRACE_AFTER_EXIT, &mut self.reading).await;
        self.reading.abort();
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(|it| it.into_inner()))
    }
}

/// A run ended by its bound or a stop is let go of uncollected. A piped
/// program is not: ssh reads on and writes its errors after the caller lets go.
impl Drop for CapturedProgram {
    fn drop(&mut self) {
        self.standard_output.reading.abort();
        self.standard_error.reading.abort();
    }
}

async fn read_into(reader: AsyncFd<OwnedFd>, sink: &Mutex<Vec<u8>>, kept: usize) {
    let mut chunk = [0; 8192];
    loop {
        let Ok(mut ready) = reader.readable().await else {
            return;
        };
        let read = |reader: &AsyncFd<OwnedFd>| {
            rustix::io::read(reader.get_ref(), &mut chunk).map_err(io::Error::from)
        };
        match ready.try_io(read) {
            Ok(Ok(0)) => return,
            Ok(Ok(count)) => {
                let mut bytes = sink.lock().unwrap_or_else(|it| it.into_inner());
                let room = kept.saturating_sub(bytes.len());
                bytes.extend_from_slice(&chunk[..count.min(room)]);
            }
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(Err(_)) => return,
            Err(_would_block) => {}
        }
    }
}

/// A launch's words as C strings, made before a spawn so a forked child
/// allocates nothing.
struct LaunchStrings {
    program: CString,
    arguments: Vec<CString>,
    environment: Vec<CString>,
    directory: CString,
}

impl LaunchStrings {
    fn new(launch: &Launch<'_>) -> io::Result<LaunchStrings> {
        let mut arguments = vec![c_string(&launch.argument_zero)?];
        for argument in launch.arguments {
            arguments.push(c_string(OsStr::new(argument))?);
        }
        Ok(LaunchStrings {
            program: c_string(launch.program.as_os_str())?,
            arguments,
            environment: environment(launch.environment, launch.removed)?,
            directory: c_string(launch.directory.as_os_str())?,
        })
    }

    fn spawn<'a>(&'a self, actions: &'a FileActions, attributes: &'a Attributes) -> Spawn<'a> {
        Spawn {
            program: &self.program,
            actions,
            attributes,
            arguments: null_terminated(&self.arguments),
            environment: null_terminated(&self.environment),
        }
    }
}

/// Everything a spawn reads, built before it so a forked child allocates nothing.
struct Spawn<'a> {
    program: &'a CStr,
    actions: &'a FileActions,
    attributes: &'a Attributes,
    arguments: Vec<*mut libc::c_char>,
    environment: Vec<*mut libc::c_char>,
}

impl Spawn<'_> {
    /// posix_spawn's own error number, as it returns one rather than setting errno.
    fn run(&self, pid: &mut libc::pid_t) -> libc::c_int {
        // SAFETY: every pointer is to a live, NUL-terminated string or a
        // null-terminated array of them, and both objects are initialised.
        unsafe {
            libc::posix_spawn(
                pid,
                self.program.as_ptr(),
                self.actions.as_ptr(),
                self.attributes.as_ptr(),
                self.arguments.as_ptr(),
                self.environment.as_ptr(),
            )
        }
    }
}

/// Resolves once `pid` has exited, with how it ended, reaping it.
pub(crate) async fn wait_for_exit(pid: i32) -> io::Result<SessionExit> {
    if let Some(watch) = sys::exit_watch(pid)? {
        let _ready = watch.readable().await?;
    }
    reap(pid)
}

/// Reads as ready once the process it watches exits.
type ExitWatch = AsyncFd<OwnedFd>;

fn reap(pid: i32) -> io::Result<SessionExit> {
    let mut status = 0;
    loop {
        // SAFETY: waitpid writes one live int.
        let reaped = unsafe { libc::waitpid(pid, &raw mut status, 0) };
        if reaped == pid {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    Ok(if libc::WIFSIGNALED(status) {
        SessionExit::Signal(libc::WTERMSIG(status))
    } else {
        SessionExit::Code(libc::WEXITSTATUS(status))
    })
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

pub(crate) fn is_taken(pid: i32) -> bool {
    // kill(0) and kill(-n) name process groups, which read as alive for good.
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only checks that the pid exists.
    let answer = unsafe { libc::kill(pid, 0) };
    answer == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Hangs up on the program's process group, as closing a terminal window does.
pub(crate) fn hang_up(pid: i32) {
    signal_group(pid, libc::SIGHUP);
}

/// For a program that outlives its hang-up.
pub(crate) fn kill(pid: i32) {
    signal_group(pid, libc::SIGKILL);
}

fn signal_group(pid: i32, signal: libc::c_int) {
    // SAFETY: kill takes no pointers. The group is the session's own: its
    // leader is our unreaped child, so the id cannot have been reused.
    unsafe { libc::kill(-pid, signal) };
}

fn c_string(text: &OsStr) -> io::Result<CString> {
    CString::new(text.as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

fn null_terminated(strings: &[CString]) -> Vec<*mut libc::c_char> {
    strings
        .iter()
        .map(|string| string.as_ptr().cast_mut())
        .chain(std::iter::once(std::ptr::null_mut()))
        .collect()
}

/// A key overridden twice takes its last value.
fn environment(overrides: &[(String, String)], removed: &[&str]) -> io::Result<Vec<CString>> {
    let overridden = |key: &OsStr| {
        overrides.iter().any(|(name, _)| OsStr::new(name) == key)
            || removed.iter().any(|name| OsStr::new(name) == key)
    };
    let last_overrides = overrides
        .iter()
        .enumerate()
        .filter(|(index, (key, _))| !overrides[index + 1..].iter().any(|(later, _)| later == key));
    std::env::vars_os()
        .filter(|(key, _)| !overridden(key))
        .chain(last_overrides.map(|(_, (key, value))| (OsString::from(key), OsString::from(value))))
        .map(|(key, value)| {
            let mut entry = key.into_vec();
            entry.push(b'=');
            entry.extend_from_slice(value.as_bytes());
            CString::new(entry).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
        })
        .collect()
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        return Ok(());
    }
    Err(io::Error::from_raw_os_error(result))
}

struct Attributes(Box<MaybeUninit<libc::posix_spawnattr_t>>);

impl Attributes {
    fn new(flags: libc::c_short) -> io::Result<Self> {
        let mut attributes = Box::new(MaybeUninit::uninit());
        // SAFETY: init writes the object it is given.
        check(unsafe { libc::posix_spawnattr_init(attributes.as_mut_ptr()) })?;
        let mut attributes = Self(attributes);
        let pointer = attributes.0.as_mut_ptr();
        // The app ignores SIGPIPE, and an ignored signal stays ignored across exec.
        // SAFETY: sigset_t is plain data, filled and emptied before use.
        let (mut all, mut none) = unsafe {
            (
                MaybeUninit::<libc::sigset_t>::zeroed().assume_init(),
                MaybeUninit::<libc::sigset_t>::zeroed().assume_init(),
            )
        };
        // SAFETY: each call reads or writes the initialised attributes and live sets.
        unsafe {
            libc::sigfillset(&raw mut all);
            libc::sigemptyset(&raw mut none);
            check(libc::posix_spawnattr_setsigdefault(pointer, &raw const all))?;
            check(libc::posix_spawnattr_setsigmask(pointer, &raw const none))?;
            check(libc::posix_spawnattr_setflags(pointer, flags))?;
        }
        Ok(attributes)
    }

    fn as_ptr(&self) -> *const libc::posix_spawnattr_t {
        self.0.as_ptr()
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the attributes were initialised in `new`.
        unsafe { libc::posix_spawnattr_destroy(self.0.as_mut_ptr()) };
    }
}

struct FileActions(Box<MaybeUninit<libc::posix_spawn_file_actions_t>>);

impl FileActions {
    fn new() -> io::Result<Self> {
        let mut actions = Box::new(MaybeUninit::uninit());
        // SAFETY: init writes the object it is given.
        check(unsafe { libc::posix_spawn_file_actions_init(actions.as_mut_ptr()) })?;
        Ok(Self(actions))
    }

    fn as_ptr(&self) -> *const libc::posix_spawn_file_actions_t {
        self.0.as_ptr()
    }

    fn open(&mut self, descriptor: libc::c_int, path: &CStr, flags: libc::c_int) -> io::Result<()> {
        // SAFETY: the actions were initialised in `new`; the path is copied.
        check(unsafe {
            libc::posix_spawn_file_actions_addopen(
                self.0.as_mut_ptr(),
                descriptor,
                path.as_ptr(),
                flags,
                0,
            )
        })
    }

    fn dup2(&mut self, from: libc::c_int, to: libc::c_int) -> io::Result<()> {
        // SAFETY: the actions were initialised in `new`.
        check(unsafe { libc::posix_spawn_file_actions_adddup2(self.0.as_mut_ptr(), from, to) })
    }

    fn chdir(&mut self, directory: &CStr) -> io::Result<()> {
        // SAFETY: the actions were initialised in `new`; the path is copied.
        check(unsafe {
            libc::posix_spawn_file_actions_addchdir_np(self.0.as_mut_ptr(), directory.as_ptr())
        })
    }
}

impl Drop for FileActions {
    fn drop(&mut self) {
        // SAFETY: the actions were initialised in `new`.
        unsafe { libc::posix_spawn_file_actions_destroy(self.0.as_mut_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_overridden_twice_takes_its_last_value() {
        let built = environment(
            &[
                ("MULTISHELL_PROBE".to_owned(), "first".to_owned()),
                ("MULTISHELL_PROBE".to_owned(), "last".to_owned()),
            ],
            &[],
        )
        .unwrap();
        let probes: Vec<_> = built
            .iter()
            .filter(|entry| entry.to_bytes().starts_with(b"MULTISHELL_PROBE="))
            .collect();
        assert_eq!(probes, [c"MULTISHELL_PROBE=last"]);
    }

    #[test]
    fn a_removed_variable_is_left_out_unless_the_launch_sets_it() {
        let is_path = |entry: &&CString| entry.to_bytes().starts_with(b"PATH=");
        let removed = environment(&[], &["PATH"]).unwrap();
        assert!(!removed.iter().any(|entry| is_path(&entry)));
        let set = environment(&[("PATH".to_owned(), "/x".to_owned())], &["PATH"]).unwrap();
        let paths: Vec<_> = set.iter().filter(is_path).collect();
        assert_eq!(paths, [c"PATH=/x"]);
    }

    #[test]
    fn the_shell_variable_names_the_login_shell_unless_it_is_empty() {
        assert_eq!(
            login_shell(Some(OsStr::new("/usr/bin/fish"))),
            Path::new("/usr/bin/fish")
        );
        assert_eq!(
            login_shell(Some(OsStr::new(""))),
            Path::new(sys::DEFAULT_SHELL)
        );
        assert_eq!(login_shell(None), Path::new(sys::DEFAULT_SHELL));
    }

    #[test]
    fn a_pid_of_zero_or_below_names_no_running_process() {
        for pid in [0, -1, -2] {
            assert!(!is_taken(pid), "pid {pid}");
        }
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
        let (program, _pipes) = PipedProgram::start(&launch).unwrap();
        let pid = program.pid;

        drop(program);
        let exit = wait_for_exit(pid).await.unwrap();

        assert_eq!(exit, SessionExit::Code(0));
        assert!(finished.exists());
    }
}
