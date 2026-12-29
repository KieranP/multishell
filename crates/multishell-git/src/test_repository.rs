//! Scratch repositories for the tests of what is asked of git.
// Test code alone turns this module on, so a repository it cannot make fails the test.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use multishell_subprocess::executable::find_on_own_path;
use multishell_test_support::scratch::scratch_dir;

pub fn git_for_tests() -> PathBuf {
    find_on_own_path("git").expect("git on the PATH")
}

/// A throwaway repository needs no flush to disk and no index threads.
const FIXTURE_SPEEDUPS: [&str; 6] = [
    "-c",
    "core.fsync=none",
    "-c",
    "index.threads=1",
    "-c",
    "core.preloadIndex=false",
];

/// git as a user would run it, with no config of the account's own. A commit's
/// detached auto maintenance would prune a test's half-made `.git/worktrees`.
pub fn git_in(folder: &Path, arguments: &[&str]) -> String {
    let output = run_in(folder, arguments);
    assert!(output.status.success(), "{arguments:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// `git_in` where it may exit non-zero, as one stopping on a conflict does.
pub fn try_git(folder: &Path, arguments: &[&str]) {
    let _stopped = run_in(folder, arguments);
}

fn run_in(folder: &Path, arguments: &[&str]) -> Output {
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
        .args(FIXTURE_SPEEDUPS)
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap()
}

/// A repository `widgets` with one commit on main, in a scratch folder that
/// has room beside it for linked worktrees.
pub fn repository() -> (tempfile::TempDir, PathBuf) {
    let scratch = scratch_dir("git");
    let top = scratch.path().join("widgets");
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q"]);
    git_in(&top, &["commit", "-q", "--allow-empty", "-m", "first"]);
    (scratch, top)
}

/// Writes `file` under `top`, making the folders it names.
pub fn write_file(top: &Path, file: &str, content: impl AsRef<[u8]>) {
    let path = top.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// `write_file`, then a commit of that file alone with its name as the subject.
pub fn commit_file(top: &Path, file: &str, content: impl AsRef<[u8]>) {
    commit_files(top, &[(file, content)], file);
}

/// Writes and stages each file, then commits the index.
pub fn commit_files(top: &Path, files: &[(&str, impl AsRef<[u8]>)], message: &str) {
    for (file, content) in files {
        write_file(top, file, content);
        git_in(top, &["add", "--", file]);
    }
    git_in(top, &["commit", "-q", "-m", message]);
}

/// A worktree beside `top` on a new branch cut from what `top` has checked out.
pub fn linked_worktree(top: &Path, branch: &str) -> PathBuf {
    let folder = top.with_file_name(branch);
    let at = folder.to_str().unwrap();
    git_in(top, &["worktree", "add", "-q", "-b", branch, at]);
    folder
}

#[cfg(test)]
pub(crate) fn is_on_case_blind_disk(directory: &Path) -> bool {
    std::fs::write(directory.join("case-probe"), "").unwrap();
    directory.join("CASE-PROBE").exists()
}

/// An empty bare repository beside `top`, which `name` pushes to.
pub fn add_remote(top: &Path, name: &str) {
    let folder = top.with_file_name(name);
    let folder = folder.to_str().unwrap();
    git_in(top, &["init", "-q", "--bare", folder]);
    git_in(top, &["remote", "add", name, folder]);
}

/// As if `branch`, which `top` has checked out, had just been pushed to a new `origin` at `url`.
pub fn mark_as_pushed(top: &Path, branch: &str, url: &str) {
    git_in(top, &["remote", "add", "origin", url]);
    let remote_key = format!("branch.{branch}.remote");
    git_in(top, &["config", &remote_key, "origin"]);
    let merge_key = format!("branch.{branch}.merge");
    git_in(
        top,
        &["config", &merge_key, &format!("refs/heads/{branch}")],
    );
    let tracking = format!("refs/remotes/origin/{branch}");
    git_in(top, &["update-ref", &tracking, "HEAD"]);
}

/// A git that logs each call's arguments to `calls` beside it, then runs
/// `body`, which may `exec` the real one as `"$GIT" "$@"`.
pub fn scripted_git(directory: &Path, body: &str) -> PathBuf {
    let log = directory.join("calls");
    let real = git_for_tests();
    let script = format!(
        "echo \"$*\" >> '{}'\nGIT='{}'\n{body}",
        log.display(),
        real.display()
    );
    multishell_test_support::scratch::write_script(&script, &directory.join("git")).unwrap()
}

/// `scripted_git` that only runs the real one.
#[cfg(test)]
pub(crate) fn logging_git(directory: &Path) -> PathBuf {
    scripted_git(directory, "exec \"$GIT\" \"$@\"")
}

/// `scripted_git` that fails the calls whose arguments match `pattern`, a shell's.
pub fn git_failing_at(directory: &Path, pattern: &str) -> PathBuf {
    let body = format!("case \"$*\" in {pattern}) exit 128;; esac\nexec \"$GIT\" \"$@\"");
    scripted_git(directory, &body)
}

/// What `scripted_git` in `directory` was asked, one call a line.
pub fn logged_calls(directory: &Path) -> Vec<String> {
    let log = std::fs::read_to_string(directory.join("calls")).unwrap_or_default();
    log.lines().map(str::to_owned).collect()
}

/// git with file URLs allowed, as a submodule from a scratch folder needs.
pub(crate) fn git_allowing_files(folder: &Path, arguments: &[&str]) -> String {
    let mut allowing = vec!["-c", "protocol.file.allow=always"];
    allowing.extend_from_slice(arguments);
    git_in(folder, &allowing)
}

/// A repository with one committed file, `readme.txt`, at `folder`.
pub fn upstream_at(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    git_in(folder, &["init", "-q"]);
    commit_file(folder, "readme.txt", "first\n");
}

/// Commits a submodule at `path` from `upstream` to `top`, and returns a linked
/// worktree `feature` beside it with that submodule initialised.
pub fn worktree_with_submodule(top: &Path, path: &str, upstream: &Path) -> PathBuf {
    let upstream = upstream.to_str().unwrap();
    git_allowing_files(top, &["submodule", "add", "-q", upstream, path]);
    git_in(top, &["commit", "-q", "-m", "add the submodule"]);
    let folder = linked_worktree(top, "feature");
    git_allowing_files(
        &folder,
        &["submodule", "update", "--init", "--recursive", "-q"],
    );
    folder
}

#[cfg(test)]
pub(crate) async fn base_of(top: &Path) -> crate::DefaultBranch {
    let scan = crate::scan_branches(&git_for_tests(), top, None).await;
    scan.unwrap().default_branch.unwrap()
}

/// A submodule's checkout, and one made with `--separate-git-dir`.
#[cfg(test)]
pub(crate) fn checkouts_with_git_folders_elsewhere() -> (tempfile::TempDir, [PathBuf; 2]) {
    let (scratch, top) = repository();
    let upstream = top.with_file_name("upstream");
    upstream_at(&upstream);
    let upstream = upstream.to_str().unwrap();
    git_allowing_files(&top, &["submodule", "add", "-q", upstream, "sub"]);
    let separate = top.with_file_name("separate");
    upstream_at(&separate);
    let elsewhere = top.with_file_name("separate-git");
    let elsewhere = elsewhere.to_str().unwrap();
    git_in(&separate, &["init", "-q", "--separate-git-dir", elsewhere]);
    (scratch, [top.join("sub"), separate])
}

/// Every file git keeps for the repository at `top`, with its size and when it was written.
pub fn git_directory_files(top: &Path) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    let mut found = BTreeMap::new();
    files_under(&top.join(".git"), &mut found);
    found
}

fn files_under(folder: &Path, found: &mut BTreeMap<PathBuf, (u64, SystemTime)>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let facts = std::fs::symlink_metadata(&path).unwrap();
        if facts.is_dir() {
            files_under(&path, found);
        }
        found.insert(path, (facts.len(), facts.modified().unwrap()));
    }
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
