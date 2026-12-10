//! What a folder is to git, which decides whether it can be a project.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::worktree_list::parse_listing;
use super::{git_on_path, path_lines, run, same_place};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderKind {
    /// Nothing is at the path, so its project shows dimmed.
    Missing,
    /// Not in a repository, or git could not read it or is not installed.
    NotARepository,
    /// In a repository whose main worktree is at `main_worktree`, which names
    /// the project whether the folder was that, a subfolder or a linked one.
    Repository {
        #[serde(with = "crate::protocol::wire_path")]
        main_worktree: PathBuf,
    },
}

/// What `directory` is to git, answered from the daemon's own PATH.
pub(crate) async fn folder_kind(directory: &Path) -> FolderKind {
    let Some(git) = git_on_path() else {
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
    let main = parse_listing(&listing.standard_output).into_iter().next()?;
    let has_git_entry = {
        let entry = main.folder.join(".git");
        tokio::task::spawn_blocking(move || entry.symlink_metadata().is_ok())
            .await
            .unwrap_or(true)
    };
    if main.is_bare || has_git_entry {
        return Some(main.folder);
    }
    let arguments = [
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
        "--show-toplevel",
    ];
    let Ok(output) = run(git, directory, &arguments).await else {
        return Some(main.folder);
    };
    match path_lines(&output.standard_output).as_slice() {
        [common, top] if same_place(common, &main.folder) => Some(top.clone()),
        _ => Some(main.folder),
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{physical_path, scratch_dir};

    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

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
}
