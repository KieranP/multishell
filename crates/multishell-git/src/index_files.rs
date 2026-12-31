//! Where a checkout's index is, and the files it tracks.

use std::path::{Path, PathBuf};

use super::output_text::{first_path, nul_paths};
use super::{GitRefusal, output_of};

/// A checkout's index and the files it tracks, by their full paths.
pub struct IndexFiles {
    pub index: PathBuf,
    pub tracked: Vec<PathBuf>,
}

pub async fn index_files(git: &Path, folder: &Path) -> Result<IndexFiles, GitRefusal> {
    let index_arguments = ["rev-parse", "--git-path", "index"];
    let (index, tracked) = tokio::try_join!(
        output_of(git, folder, &index_arguments),
        output_of(git, folder, &["ls-files", "-z"]),
    )?;
    let named = first_path(&index.standard_output);
    let named = named.ok_or_else(|| GitRefusal::of(&index, &index_arguments))?;
    Ok(IndexFiles {
        index: folder.join(named),
        tracked: nul_paths(&tracked.standard_output)
            .map(|path| folder.join(path))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{commit_file, git_for_tests, git_in, repository};

    #[tokio::test]
    async fn a_linked_worktree_names_its_own_index_and_its_files_by_full_paths() {
        let (_scratch, top) = repository();
        commit_file(&top, "a file.txt", "text");
        let linked = top.with_file_name("linked");
        git_in(&top, &["worktree", "add", linked.to_str().unwrap()]);

        let files = index_files(&git_for_tests(), &linked).await.unwrap();

        let index = files.index.canonicalize().unwrap();
        let expected = top.join(".git/worktrees/linked/index");
        assert_eq!(index, expected.canonicalize().unwrap());
        assert_eq!(files.tracked, [linked.join("a file.txt")]);
    }
}
