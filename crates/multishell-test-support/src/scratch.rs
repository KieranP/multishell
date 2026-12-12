use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// A directory of the test's own, removed when dropped. `tag` only marks one a
/// crashed test left behind.
pub fn scratch_dir(tag: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(&format!("multishell-{tag}-"))
        .tempdir()
        .expect("a scratch directory")
}

/// An executable `/bin/sh` script holding `body`, standing in for a program
/// the code under test looks up on a PATH.
pub fn write_script(body: &str, at: &Path) -> io::Result<PathBuf> {
    fs::write(at, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(at, fs::Permissions::from_mode(0o755))?;
    Ok(at.to_path_buf())
}

/// As `realpath` gives it, which a shell's `pwd -P` matches: `/private/var`
/// where macOS's temp directory says `/var`.
pub fn physical_path(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

/// Under `/tmp`, as macOS's temp directory nearly fills `sun_path`. Dropped,
/// it removes the socket and the claim file beside it.
pub struct ScratchSocket {
    path: PathBuf,
}

impl ScratchSocket {
    pub fn new(tag: &str) -> Self {
        let random = RandomState::new().hash_one(std::process::id()) as u32;
        Self {
            path: PathBuf::from(format!("/tmp/ms-{tag}-{random:08x}.sock")),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn lock_path(&self) -> PathBuf {
        let mut lock = self.path.clone().into_os_string();
        lock.push(".lock");
        PathBuf::from(lock)
    }
}

impl Drop for ScratchSocket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.lock_path());
    }
}
