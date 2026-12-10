//! Programs started in a session of their own: a session's, with the pty as its
//! terminal, or one run to its end such as git. Exits awaited without a thread.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::File;
use std::io::{self, Read};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use tokio::io::unix::AsyncFd;

#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "macos")]
use macos as sys;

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

/// What a program run to its end wrote to its standard output, and how it ended.
#[derive(Debug)]
pub(crate) struct ProgramOutput {
    pub(crate) exit: SessionExit,
    pub(crate) standard_output: Vec<u8>,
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

/// Runs a program with no terminal, nothing to read and its errors discarded,
/// in a session of its own, and collects its output until it exits.
pub(crate) async fn run_to_end(launch: &Launch<'_>) -> io::Result<ProgramOutput> {
    let (output_reader, output_writer) = sys::close_on_exec_pipe()?;
    let pid = spawn_detached(launch, &output_writer)?;
    // Only the child's copy may stay open, or the read below never ends.
    drop(output_writer);
    let standard_output = tokio::task::spawn_blocking(move || read_to_end(output_reader))
        .await
        .map_err(io::Error::other)??;
    Ok(ProgramOutput {
        exit: wait_for_exit(pid).await?,
        standard_output,
    })
}

/// Apart from `run_to_end`, as the spawn's pointers may not cross an await.
fn spawn_detached(launch: &Launch<'_>, output: &OwnedFd) -> io::Result<i32> {
    let strings = LaunchStrings::new(launch)?;
    let attributes = Attributes::new(sys::DETACHED_SPAWN_FLAGS)?;
    let mut actions = FileActions::new()?;
    actions.open(0, c"/dev/null", libc::O_RDONLY)?;
    actions.dup2(output.as_raw_fd(), 1)?;
    actions.open(2, c"/dev/null", libc::O_WRONLY)?;
    actions.chdir(&strings.directory)?;
    let mut pid = 0;
    check(strings.spawn(&actions, &attributes).run(&mut pid))?;
    Ok(pid)
}

fn read_to_end(reader: OwnedFd) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::from(reader).read_to_end(&mut bytes)?;
    Ok(bytes)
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
}
