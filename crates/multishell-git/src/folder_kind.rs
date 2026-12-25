//! What a folder is to git, which decides whether it can be a project.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::worktree_list::{parse_listing, same_place};
use super::{path_lines, run};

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
        #[serde(with = "multishell_core::shared::wire_path")]
        main_worktree: PathBuf,
        /// The folder is a checkout's own top. A submodule nobody initialised is not, as git
        /// there reads the repository around it.
        is_top: bool,
    },
}

/// What `folder` is to git.
pub async fn folder_kind(git: &Path, folder: &Path) -> FolderKind {
    let exists = {
        let folder = folder.to_path_buf();
        tokio::task::spawn_blocking(move || folder.exists()).await
    };
    if !exists.unwrap_or(false) {
        return FolderKind::Missing;
    }
    let prefix = match run(git, folder, &["rev-parse", "--show-prefix"]).await {
        Ok(output) if output.succeeded() => output.standard_output,
        _ => return FolderKind::NotARepository,
    };
    let main_worktree = main_worktree(git, folder)
        .await
        .unwrap_or_else(|| folder.to_path_buf());
    FolderKind::Repository {
        main_worktree,
        is_top: prefix.trim_ascii().is_empty(),
    }
}

/// The first entry git lists, unless that is a git directory standing in for
/// a checkout, where `--show-toplevel` names the checkout.
async fn main_worktree(git: &Path, folder: &Path) -> Option<PathBuf> {
    let listing = run(git, folder, &["worktree", "list", "--porcelain", "-z"])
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
    let Ok(output) = run(git, folder, &arguments).await else {
        return Some(main.folder);
    };
    match path_lines(&output.standard_output).as_slice() {
        [common, top] if same_place(common, &main.folder) => Some(top.clone()),
        _ => Some(main.folder),
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::test_repository::{
        checkouts_with_git_folders_elsewhere, git_for_tests, git_in, linked_worktree, repository,
    };

    #[tokio::test]
    async fn a_subfolder_of_a_repository_is_named_by_its_main_worktree() {
        let (_scratch, top) = repository();
        let inside = top.join("src");
        std::fs::create_dir(&inside).unwrap();

        assert_eq!(
            folder_kind(&git_for_tests(), &inside).await,
            FolderKind::Repository {
                main_worktree: top,
                is_top: false
            }
        );
    }

    #[tokio::test]
    async fn a_linked_worktree_is_named_by_the_main_one() {
        let (_scratch, top) = repository();
        let linked = linked_worktree(&top, "search");

        assert_eq!(
            folder_kind(&git_for_tests(), &linked).await,
            FolderKind::Repository {
                main_worktree: top,
                is_top: true
            }
        );
    }

    #[tokio::test]
    async fn a_bare_repository_is_its_own_main_worktree() {
        let scratch = scratch_dir("git");
        let bare = scratch.path().join("widgets.git");
        std::fs::create_dir(&bare).unwrap();
        git_in(&bare, &["init", "-q", "--bare"]);

        assert_eq!(
            folder_kind(&git_for_tests(), &bare).await,
            FolderKind::Repository {
                main_worktree: bare,
                is_top: true
            }
        );
    }

    #[tokio::test]
    async fn a_checkout_whose_git_folder_is_elsewhere_is_named_by_itself() {
        let (_scratch, checkouts) = checkouts_with_git_folders_elsewhere();
        for checkout in checkouts {
            assert_eq!(
                folder_kind(&git_for_tests(), &checkout).await,
                FolderKind::Repository {
                    main_worktree: checkout,
                    is_top: true
                }
            );
        }
    }

    #[tokio::test]
    async fn a_plain_folder_is_not_a_repository_and_a_gone_one_is_missing() {
        let scratch = scratch_dir("git");
        let git = git_for_tests();

        assert_eq!(
            folder_kind(&git, scratch.path()).await,
            FolderKind::NotARepository
        );
        assert_eq!(
            folder_kind(&git, &scratch.path().join("gone")).await,
            FolderKind::Missing
        );
    }
}
