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

/// `scratch_dir` where a socket path fits: macOS's own temp directory nearly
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

/// An executable `/bin/sh` script holding `body`, standing in for a program
/// the code under test looks up on a PATH.
pub fn write_script(body: &str, at: &Path) -> io::Result<PathBuf> {
    write_in_another_process(&format!("#!/bin/sh\n{body}\n"), at)?;
    fs::set_permissions(at, fs::Permissions::from_mode(0o755))?;
    Ok(at.to_path_buf())
}

/// Linux runs no file held open for writing, and a program another test starts
/// meanwhile holds for a moment whatever this process has open.
fn write_in_another_process(text: &str, at: &Path) -> io::Result<()> {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "exec /bin/cat > \"$1\"", "sh"])
        .arg(at)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = writer.stdin.take().expect("a piped stdin");
    let written = input.write_all(text.as_bytes());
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
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[test]
    fn a_script_runs_as_soon_as_it_is_written_while_other_threads_start_programs() {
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
                    let script = write_script("exit 0", &at).unwrap();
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
    fn a_scratch_directorys_path_holds_no_link() {
        for folder in [scratch_dir("physical"), short_scratch_dir("physical")] {
            assert_eq!(fs::canonicalize(folder.path()).unwrap(), folder.path());
        }
    }

    #[test]
    fn a_mode_is_put_back_as_its_guard_goes() {
        let folder = scratch_dir("mode");
        let mode = || fs::metadata(folder.path()).unwrap().permissions().mode() & 0o777;
        let found = mode();

        let restored = set_mode_until_dropped(folder.path(), 0o500);
        assert_eq!(mode(), 0o500);
        drop(restored);

        assert_eq!(mode(), found);
    }
}
