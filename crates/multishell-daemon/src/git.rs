//! What the daemon asks git about a folder. Git is run, not linked, as the
//! Swift app did; Docs/design/architecture.md says why.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::executable::find_executable;
use crate::process::{Launch, ProgramOutput, run_to_end};

/// Variables that point git at another repository than the folder's own.
const REPOSITORY_LOCATING_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// What a folder is to git, which decides whether it can be a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderKind {
    /// Nothing is at the path, so its project shows dimmed.
    Missing,
    /// Not in a repository, or git could not read it or is not installed.
    NotARepository,
    /// In a repository whose main worktree is at `main_worktree`, which names
    /// the project whether the folder was that, a subfolder or a linked one.
    Repository { main_worktree: PathBuf },
}

/// What `directory` is to git, answered from the daemon's own PATH.
pub(crate) async fn folder_kind(directory: &Path) -> FolderKind {
    let Some(git) = std::env::var_os("PATH").and_then(|path| find_executable("git", &path)) else {
        return FolderKind::NotARepository;
    };
    folder_kind_with(&git, directory).await
}

async fn folder_kind_with(git: &Path, directory: &Path) -> FolderKind {
    let exists = {
        let directory = directory.to_path_buf();
        tokio::task::spawn_blocking(move || directory.exists()).await
    };
    if !exists.unwrap_or(false) {
        return FolderKind::Missing;
    }
    if !run(git, directory, &["rev-parse", "--git-dir"])
        .await
        .is_ok_and(|output| output.succeeded())
    {
        return FolderKind::NotARepository;
    }
    let main_worktree = main_worktree(git, directory)
        .await
        .unwrap_or_else(|| directory.to_path_buf());
    FolderKind::Repository { main_worktree }
}

/// The first entry git lists, unless that is a git directory standing in for
/// a checkout, where `--show-toplevel` names the checkout.
async fn main_worktree(git: &Path, directory: &Path) -> Option<PathBuf> {
    let listing = run(git, directory, &["worktree", "list", "--porcelain", "-z"])
        .await
        .ok()?;
    let (main, is_bare) = first_listed_worktree(&listing.standard_output)?;
    let has_git_entry = {
        let entry = main.join(".git");
        tokio::task::spawn_blocking(move || entry.symlink_metadata().is_ok())
            .await
            .unwrap_or(true)
    };
    if is_bare || has_git_entry {
        return Some(main);
    }
    let arguments = [
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
        "--show-toplevel",
    ];
    let Ok(output) = run(git, directory, &arguments).await else {
        return Some(main);
    };
    let paths = lines(&output.standard_output);
    match paths.as_slice() {
        [common, top] if same_place(Path::new(common), &main) => Some(PathBuf::from(top)),
        _ => Some(main),
    }
}

/// The first record's path and whether it is bare, from NUL-ended fields
/// with an empty field closing each record.
fn first_listed_worktree(porcelain: &[u8]) -> Option<(PathBuf, bool)> {
    let text = String::from_utf8_lossy(porcelain);
    let record = text.split("\0\0").next()?;
    let mut path = None;
    let mut is_bare = false;
    for field in record.split('\0') {
        if let Some(listed) = field.strip_prefix("worktree ") {
            path = Some(PathBuf::from(listed)).filter(|path| !path.as_os_str().is_empty());
        }
        is_bare |= field == "bare";
    }
    Some((path?, is_bare))
}

fn lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Git in `directory`, with no repository named by the environment and in
/// English, as alerts quote git's own words.
async fn run(git: &Path, directory: &Path, arguments: &[&str]) -> io::Result<ProgramOutput> {
    let arguments: Vec<String> = arguments
        .iter()
        .map(|&argument| argument.to_owned())
        .collect();
    let locale_variables: Vec<String> = std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .filter(|name| name == "LANG" || name == "LANGUAGE" || name.starts_with("LC_"))
        .collect();
    let removed: Vec<&str> = REPOSITORY_LOCATING_VARIABLES
        .into_iter()
        .chain(locale_variables.iter().map(String::as_str))
        .collect();
    run_to_end(&Launch {
        program: git,
        argument_zero: OsStr::new("git").to_owned(),
        arguments: &arguments,
        directory,
        environment: &[],
        removed: &removed,
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use multishell_test_support::scratch::{physical_path, scratch_dir};

    use super::*;

    fn git_for_tests() -> PathBuf {
        find_executable("git", &std::env::var_os("PATH").unwrap()).expect("git on the PATH")
    }

    fn git_in(directory: &Path, arguments: &[&str]) {
        let status = Command::new(git_for_tests())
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
        assert!(status.status.success(), "{arguments:?}: {status:?}");
    }

    fn repository() -> (tempfile::TempDir, PathBuf) {
        let scratch = scratch_dir("git");
        let top = physical_path(scratch.path()).unwrap().join("widgets");
        std::fs::create_dir(&top).unwrap();
        git_in(&top, &["init", "-q"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "first"]);
        (scratch, top)
    }

    #[tokio::test]
    async fn a_subfolder_of_a_repository_is_named_by_its_main_worktree() {
        let (_scratch, top) = repository();
        let inside = top.join("src");
        std::fs::create_dir(&inside).unwrap();

        assert_eq!(
            folder_kind_with(&git_for_tests(), &inside).await,
            FolderKind::Repository { main_worktree: top }
        );
    }

    #[tokio::test]
    async fn a_linked_worktree_is_named_by_the_main_one() {
        let (scratch, top) = repository();
        let linked = physical_path(scratch.path())
            .unwrap()
            .join("widgets-search");
        git_in(&top, &["worktree", "add", "-q", linked.to_str().unwrap()]);

        assert_eq!(
            folder_kind_with(&git_for_tests(), &linked).await,
            FolderKind::Repository { main_worktree: top }
        );
    }

    #[tokio::test]
    async fn a_bare_repository_is_its_own_main_worktree() {
        let scratch = scratch_dir("git");
        let bare = physical_path(scratch.path()).unwrap().join("widgets.git");
        std::fs::create_dir(&bare).unwrap();
        git_in(&bare, &["init", "-q", "--bare"]);

        assert_eq!(
            folder_kind_with(&git_for_tests(), &bare).await,
            FolderKind::Repository {
                main_worktree: bare
            }
        );
    }

    #[tokio::test]
    async fn a_plain_folder_is_not_a_repository_and_a_gone_one_is_missing() {
        let scratch = scratch_dir("git");
        let git = git_for_tests();

        assert_eq!(
            folder_kind_with(&git, scratch.path()).await,
            FolderKind::NotARepository
        );
        assert_eq!(
            folder_kind_with(&git, &scratch.path().join("gone")).await,
            FolderKind::Missing
        );
    }

    #[test]
    fn the_first_listed_record_is_the_main_worktree_and_says_whether_it_is_bare() {
        let listing = b"worktree /r/w\0HEAD abc\0branch refs/heads/main\0\0worktree /r/x\0bare\0\0";
        assert_eq!(
            first_listed_worktree(listing),
            Some((PathBuf::from("/r/w"), false))
        );
        assert_eq!(
            first_listed_worktree(b"worktree /r/b.git\0bare\0\0"),
            Some((PathBuf::from("/r/b.git"), true))
        );
        assert_eq!(first_listed_worktree(b""), None);
    }
}
