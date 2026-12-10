//! Scratch repositories for the tests of what the daemon asks git.

use std::path::{Path, PathBuf};
use std::process::Command;

use multishell_test_support::scratch::{physical_path, scratch_dir};

use crate::executable::find_executable;

pub(crate) fn git_for_tests() -> PathBuf {
    find_executable("git", &std::env::var_os("PATH").unwrap()).expect("git on the PATH")
}

/// git as a user would run it, with no config of the account's own.
pub(crate) fn git_in(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new(git_for_tests())
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@t",
        ])
        .args(arguments)
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{arguments:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository `widgets` with one commit on main, in a scratch folder that
/// has room beside it for linked worktrees.
pub(crate) fn repository() -> (tempfile::TempDir, PathBuf) {
    let scratch = scratch_dir("git");
    let top = physical_path(scratch.path()).unwrap().join("widgets");
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q"]);
    git_in(&top, &["commit", "-q", "--allow-empty", "-m", "first"]);
    (scratch, top)
}

/// A git that logs each call's arguments to `calls` beside it, then runs
/// `body`, which may `exec` the real one as `"$GIT" "$@"`.
pub(crate) fn logging_git(directory: &Path, body: &str) -> PathBuf {
    let log = directory.join("calls");
    let real = git_for_tests();
    let script = format!(
        "echo \"$*\" >> '{}'\nGIT='{}'\n{body}",
        log.display(),
        real.display()
    );
    multishell_test_support::scratch::write_script(&script, &directory.join("git")).unwrap()
}

/// What `logging_git` in `directory` was asked, one call a line.
pub(crate) fn logged_calls(directory: &Path) -> Vec<String> {
    let log = std::fs::read_to_string(directory.join("calls")).unwrap_or_default();
    log.lines().map(str::to_owned).collect()
}
