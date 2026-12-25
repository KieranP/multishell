//! The git directory every worktree of a repository shares, and whether the disk
//! it is on takes two spellings of a name for one.

use std::fs::symlink_metadata;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use multishell_core::shared::system_words::system_words;

use super::{GitRefusal, output_of, path_lines};

/// The git directory every worktree of `project` shares, resolved.
pub async fn common_git_directory(git: &Path, project: &Path) -> Result<PathBuf, GitRefusal> {
    let arguments = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let output = output_of(git, project, &arguments).await?;
    let Some(common) = path_lines(&output.standard_output).into_iter().next() else {
        return Err(GitRefusal::of(&output, &arguments));
    };
    tokio::task::spawn_blocking(move || common.canonicalize())
        .await
        .unwrap_or_else(|error| Err(io::Error::other(error)))
        .map_err(|error| GitRefusal::Unanswered(system_words(&error)))
}

/// Whether names in `directory`, a checkout or a git directory, meet ignoring
/// case. One holding neither of git's own names has the system's default.
pub(super) fn is_case_blind(directory: &Path) -> bool {
    let place = |name: &str| {
        let entry = symlink_metadata(directory.join(name)).ok()?;
        Some((entry.dev(), entry.ino()))
    };
    [(".git", ".GIT"), ("HEAD", "head")]
        .into_iter()
        .find_map(|(name, respelled)| Some(place(respelled) == Some(place(name)?)))
        .unwrap_or(cfg!(target_os = "macos"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{
        git_for_tests, is_on_case_blind_disk, linked_worktree, repository,
    };

    #[tokio::test]
    async fn the_common_git_directory_is_the_same_from_every_worktree() {
        let (_scratch, top) = repository();
        let tree = linked_worktree(&top, "work");
        let git = git_for_tests();

        let from_main = common_git_directory(&git, &top).await;

        assert_eq!(from_main, Ok(top.join(".git")));
        assert_eq!(common_git_directory(&git, &tree).await, from_main);
    }

    #[test]
    fn a_checkout_and_a_git_directory_are_as_blind_to_case_as_their_disk() {
        let (scratch, top) = repository();
        let is_blind = is_on_case_blind_disk(scratch.path());

        assert_eq!(is_case_blind(&top), is_blind);
        assert_eq!(is_case_blind(&top.join(".git")), is_blind);
    }

    #[test]
    fn two_files_spelled_apart_by_case_are_no_case_blind_disk() {
        let (scratch, _top) = repository();
        if is_on_case_blind_disk(scratch.path()) {
            return;
        }
        for name in ["HEAD", "head"] {
            std::fs::write(scratch.path().join(name), "").unwrap();
        }

        assert!(!is_case_blind(scratch.path()));
    }
}
