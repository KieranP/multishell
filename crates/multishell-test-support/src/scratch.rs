use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tempfile::TempDir;

/// A directory of the test's own, removed when dropped. `tag` only marks one a
/// crashed test left behind. Its path holds no link, as git and `pwd -P` say it.
pub fn scratch_dir(tag: &str) -> TempDir {
    scratch_dir_in(&std::env::temp_dir(), tag)
}

/// `scratch_dir` where std binds and connects to a socket: macOS's own temp directory nearly
/// fills `sun_path`.
pub fn short_scratch_dir(tag: &str) -> TempDir {
    scratch_dir_in(Path::new("/tmp"), tag)
}

fn scratch_dir_in(folder: &Path, tag: &str) -> TempDir {
    // macOS says `/var` and `/tmp` for `/private/var` and `/private/tmp`.
    let folder = fs::canonicalize(folder).expect("a temporary directory");
    tempfile::Builder::new()
        .prefix(&format!("multishell-{tag}-"))
        .tempdir_in(folder)
        .expect("a scratch directory")
}

/// Runs the body beside whichever link to it was started.
const SCRIPT_RUNNER: &str = "#!/bin/sh\n. \"$0.body\"\n";
const RUNNER_MODE: u32 = 0o555;

/// An executable `/bin/sh` script running `body`, standing in for a program the code under test
/// looks up on a PATH. A link, as macOS checks each new program for up to 0.3 s before it runs.
pub fn write_script(body: &str, at: &Path) -> io::Result<PathBuf> {
    let mut body_file = at.as_os_str().to_owned();
    body_file.push(".body");
    fs::write(body_file, format!("{body}\n"))?;
    match fs::remove_file(at) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let runner = script_runner()?;
    // A link cannot reach another disk, where a copy does as well.
    fs::hard_link(&runner, at).or_else(|_| copy_program(&runner, at))?;
    Ok(at.to_path_buf())
}

/// `write_script` for a file the test moves, copies, writes over or changes the mode of.
pub fn write_standalone_script(body: &str, at: &Path) -> io::Result<PathBuf> {
    write_in_another_process(format!("#!/bin/sh\n{body}\n").as_bytes(), at)?;
    fs::set_permissions(at, fs::Permissions::from_mode(0o755))?;
    Ok(at.to_path_buf())
}

/// The one runner every script links to, left for the next run. Read-only, as a test writing
/// through its link would change every other's, and made again if one changed its mode.
fn script_runner() -> io::Result<PathBuf> {
    let runner = std::env::temp_dir().join("multishell-test-script-runner");
    let has_its_mode = |it: fs::Metadata| it.permissions().mode() & 0o777 == RUNNER_MODE;
    if fs::metadata(&runner).is_ok_and(has_its_mode)
        && fs::read(&runner).is_ok_and(|text| text == SCRIPT_RUNNER.as_bytes())
    {
        return Ok(runner);
    }
    let folder = scratch_dir("script-runner");
    let made = folder.path().join("runner");
    write_in_another_process(SCRIPT_RUNNER.as_bytes(), &made)?;
    fs::set_permissions(&made, fs::Permissions::from_mode(RUNNER_MODE))?;
    fs::rename(&made, &runner)?;
    Ok(runner)
}

/// `program` copied to `at`, ready to run at once.
pub fn copy_program(program: &Path, at: &Path) -> io::Result<()> {
    write_in_another_process(&fs::read(program)?, at)?;
    fs::set_permissions(at, fs::metadata(program)?.permissions())
}

/// Linux runs no file held open for writing, and a program another test starts
/// meanwhile holds for a moment whatever this process has open.
fn write_in_another_process(bytes: &[u8], at: &Path) -> io::Result<()> {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "exec /bin/cat > \"$1\"", "sh"])
        .arg(at)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = writer.stdin.take().expect("a piped stdin");
    let written = input.write_all(bytes);
    drop(input);
    if !writer.wait()?.success() {
        return Err(io::Error::other(format!("{} not written", at.display())));
    }
    written
}

/// Shell text that waits for `path` to exist, 30 seconds at most, or a script
/// its test left behind would spin on. `sleep` has its path, as some have no PATH.
pub fn shell_wait_for(path: &Path) -> String {
    format!(
        "i=0; while [ ! -e '{}' ] && [ $i -lt 600 ]; do i=$((i+1)); /bin/sleep 0.05; done",
        path.display()
    )
}

pub fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("the mode changed");
}

/// The permission bits alone, of what a link leads to.
pub fn mode_of(path: &Path) -> u32 {
    let found = fs::metadata(path).expect("the mode to read");
    found.permissions().mode() & 0o777
}

/// `set_mode` until the answer is dropped, so a failed assertion still leaves a
/// folder its scratch directory can remove.
pub fn set_mode_until_dropped(path: &Path, mode: u32) -> ModeRestored {
    let found = fs::metadata(path).expect("the mode to restore");
    let restored = ModeRestored {
        path: path.to_path_buf(),
        mode: found.permissions().mode(),
    };
    set_mode(path, mode);
    restored
}

/// Puts back the mode it found when dropped.
#[must_use = "the mode is restored as this is dropped"]
pub struct ModeRestored {
    path: PathBuf,
    mode: u32,
}

impl Drop for ModeRestored {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.mode));
    }
}

/// A path short enough to bind, in a folder of its own that takes along
/// whatever a server leaves beside the socket.
pub struct ScratchSocket {
    path: PathBuf,
    _folder: TempDir,
}

impl ScratchSocket {
    pub fn new(tag: &str) -> Self {
        let folder = short_scratch_dir(tag);
        Self {
            path: folder.path().join("sock"),
            _folder: folder,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_script_runs_as_soon_as_it_is_written_while_other_threads_start_programs() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let folder = scratch_dir("script");
        let has_ended = AtomicBool::new(false);
        let failures = std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    while !has_ended.load(Ordering::Relaxed) {
                        Command::new("/bin/sh").args(["-c", ":"]).status().unwrap();
                    }
                });
            }
            let failures: Vec<String> = (0..300)
                .filter_map(|index| {
                    let at = folder.path().join(index.to_string());
                    let script = write_standalone_script("exit 0", &at).unwrap();
                    Command::new(script).status().err()
                })
                .map(|error| error.to_string())
                .collect();
            has_ended.store(true, Ordering::Relaxed);
            failures
        });
        assert_eq!(failures, [""; 0]);
    }

    #[test]
    fn a_script_written_over_another_runs_its_own_body_with_its_own_name_and_arguments() {
        let folder = scratch_dir("script");
        let at = folder.path().join("tool");
        write_script("echo first", &at).unwrap();
        write_script("echo \"${0##*/} $*\"; exit 3", &at).unwrap();

        let ran = Command::new(&at).args(["a", "b"]).output().unwrap();

        assert_eq!(String::from_utf8_lossy(&ran.stdout), "tool a b\n");
        assert_eq!(ran.status.code(), Some(3));
    }

    #[test]
    fn a_scratch_directorys_path_holds_no_link() {
        for folder in [scratch_dir("physical"), short_scratch_dir("physical")] {
            assert_eq!(fs::canonicalize(folder.path()).unwrap(), folder.path());
        }
    }

    #[test]
    fn a_mode_is_put_back_as_its_guard_goes() {
        let folder = scratch_dir("mode");
        let found = mode_of(folder.path());

        let restored = set_mode_until_dropped(folder.path(), 0o500);
        assert_eq!(mode_of(folder.path()), 0o500);
        drop(restored);

        assert_eq!(mode_of(folder.path()), found);
    }
}
