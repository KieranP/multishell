//! Scratch repositories for the tests of what the daemon asks git.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use multishell_test_support::scratch::{physical_path, scratch_dir};

use crate::executable::find_executable;

pub(crate) fn git_for_tests() -> PathBuf {
    find_executable("git", &std::env::var_os("PATH").unwrap()).expect("git on the PATH")
}

/// git as a user would run it, with no config of the account's own. A commit's
/// detached auto maintenance would prune a test's half-made `.git/worktrees`.
pub(crate) fn git_in(directory: &Path, arguments: &[&str]) -> String {
    let output = run_in(directory, arguments);
    assert!(output.status.success(), "{arguments:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// `git_in` where it may exit non-zero, as one stopping on a conflict does.
pub(crate) fn try_git(directory: &Path, arguments: &[&str]) {
    let _stopped = run_in(directory, arguments);
}

fn run_in(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(git_for_tests())
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@t",
            "-c",
            "maintenance.auto=false",
        ])
        .args(arguments)
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap()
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

/// An empty bare repository beside `top`, which `name` pushes to.
pub(crate) fn add_remote(top: &Path, name: &str) {
    let folder = top.with_file_name(name);
    let folder = folder.to_str().unwrap();
    git_in(top, &["init", "-q", "--bare", folder]);
    git_in(top, &["remote", "add", name, folder]);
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

/// git with file URLs allowed, as a submodule from a scratch folder needs.
pub(crate) fn git_allowing_files(directory: &Path, arguments: &[&str]) -> String {
    let mut allowing = vec!["-c", "protocol.file.allow=always"];
    allowing.extend_from_slice(arguments);
    git_in(directory, &allowing)
}

/// A repository with one committed file, `readme.txt`, at `folder`.
pub(crate) fn upstream_at(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    git_in(folder, &["init", "-q"]);
    std::fs::write(folder.join("readme.txt"), "first\n").unwrap();
    git_in(folder, &["add", "readme.txt"]);
    git_in(folder, &["commit", "-q", "-m", "first"]);
}

/// Commits a submodule at `path` from `upstream` to `top`, and returns a linked
/// worktree `feature` beside it with that submodule initialised.
pub(crate) fn worktree_with_submodule(top: &Path, path: &str, upstream: &Path) -> PathBuf {
    let upstream = upstream.to_str().unwrap();
    git_allowing_files(top, &["submodule", "add", "-q", upstream, path]);
    git_in(top, &["commit", "-q", "-m", "add the submodule"]);
    let folder = top.with_file_name("feature");
    git_in(
        top,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            folder.to_str().unwrap(),
        ],
    );
    git_allowing_files(
        &folder,
        &["submodule", "update", "--init", "--recursive", "-q"],
    );
    folder
}

#[test]
fn a_scratch_commit_leaves_a_worktree_folder_git_would_prune_in_place() {
    let (_scratch, top) = repository();
    let unregistered = top.join(".git/worktrees/stuck");
    std::fs::create_dir_all(&unregistered).unwrap();

    git_in(
        &top,
        &[
            "-c",
            "maintenance.autoDetach=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "second",
        ],
    );

    assert!(unregistered.is_dir());
}
