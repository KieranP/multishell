//! Taking a worktree away: its directory to the Trash, then git's record;
//! see Docs/design/worktrees/creating-and-removing.md.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::disposal::dispose_of;
use crate::git::{
    GitRefusal, list_worktrees, listed_on, output_of, path_lines, record_directory_from_git_file,
    same_place,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeRemoval {
    #[serde(with = "crate::protocol::wire_path")]
    pub project: PathBuf,
    #[serde(with = "crate::protocol::wire_path")]
    pub folder: PathBuf,
    pub moves_to_trash: bool,
}

/// Refused with the worktree still there.
pub(crate) async fn remove_worktree(
    git: &Path,
    removal: &WorktreeRemoval,
) -> Result<(), GitRefusal> {
    let (project, folder) = (&removal.project, &removal.folder);
    if folder.symlink_metadata().is_ok() {
        if !is_checkout(git, project, folder).await {
            return remove_stale_record(git, project, folder).await;
        }
        refuse_over_inner_worktree(git, project, folder).await?;
        dispose_of(folder, removal.moves_to_trash)
            .await
            .map_err(|error| {
                GitRefusal(format!(
                    "{} could not be moved to the Trash or deleted: {error}",
                    folder.display()
                ))
            })?;
    }
    remove_record(git, project, folder).await
}

/// One `--force` for a tree git cannot inspect, the second for a lock. Only
/// after the directory has gone: with it there, git would unlink it.
async fn remove_record(git: &Path, project: &Path, folder: &Path) -> Result<(), GitRefusal> {
    let path = folder.display().to_string();
    let arguments = ["worktree", "remove", "--force", "--force", &path];
    let Err(refusal) = output_of(git, project, &arguments).await else {
        return Ok(());
    };
    // With the project's `.git` gone, prune would take an enclosing repository's records.
    if listed_on(git, project, folder, None).await.is_none() {
        return Err(refusal);
    }
    output_of(git, project, &["worktree", "prune"]).await?;
    match listed_on(git, project, folder, None).await {
        Some(false) => Ok(()),
        _ => Err(refusal),
    }
}

/// Whether the directory at the path is still the worktree's checkout, its
/// `.git` file naming the record whose `gitdir` names it.
async fn is_checkout(git: &Path, project: &Path, folder: &Path) -> bool {
    let own = record_naming(git, project, folder).await;
    let named = record_directory_from_git_file(folder);
    matches!((own, named), (Some(own), Some(named)) if same_place(&own, &named))
}

/// A record whose path is now another directory: that record alone goes.
async fn remove_stale_record(git: &Path, project: &Path, folder: &Path) -> Result<(), GitRefusal> {
    let taken = || {
        GitRefusal(format!(
            "{} is not this worktree's checkout",
            folder.display()
        ))
    };
    if folder.join(".git").symlink_metadata().is_ok() {
        return Err(taken());
    }
    let record = record_naming(git, project, folder)
        .await
        .ok_or_else(taken)?;
    std::fs::remove_dir_all(&record).map_err(|_| taken())?;
    match listed_on(git, project, folder, None).await {
        Some(true) => Err(taken()),
        _ => Ok(()),
    }
}

/// The directory under `<common>/worktrees` whose `gitdir` names `folder`.
async fn record_naming(git: &Path, project: &Path, folder: &Path) -> Option<PathBuf> {
    let arguments = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let common = path_lines(&output.standard_output).into_iter().next()?;
    let entries = std::fs::read_dir(common.join("worktrees")).ok()?;
    entries
        .filter_map(Result::ok)
        .map(|it| it.path())
        .find(|record| {
            let Ok(text) = std::fs::read_to_string(record.join("gitdir")) else {
                return false;
            };
            let target = record.join(text.trim());
            target
                .parent()
                .is_some_and(|checkout| same_place(checkout, folder))
        })
}

/// Another worktree inside this one would go with its directory.
async fn refuse_over_inner_worktree(
    git: &Path,
    project: &Path,
    folder: &Path,
) -> Result<(), GitRefusal> {
    let outer = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    let worktrees = list_worktrees(git, project).await?;
    let inner = worktrees.iter().find(|other| {
        let path = other
            .folder
            .canonicalize()
            .unwrap_or_else(|_| other.folder.clone());
        path != outer && path.starts_with(&outer)
    });
    match inner {
        Some(inner) => Err(GitRefusal(format!(
            "{} holds the worktree {}, which would go with it",
            folder.display(),
            inner.folder.display()
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::has_local_branch;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn linked(scratch: &tempfile::TempDir, top: &Path, branch: &str) -> PathBuf {
        let folder = scratch.path().canonicalize().unwrap().join(branch);
        git_in(
            top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                folder.to_str().unwrap(),
            ],
        );
        folder
    }

    fn removal(top: &Path, folder: &Path) -> WorktreeRemoval {
        WorktreeRemoval {
            project: top.to_path_buf(),
            folder: folder.to_path_buf(),
            moves_to_trash: false,
        }
    }

    #[tokio::test]
    async fn a_removed_worktree_leaves_no_directory_or_record_and_keeps_its_branch() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "feat");
        std::fs::write(folder.join("notes.txt"), "uncommitted").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(()));
        assert!(!folder.exists());
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
        assert!(has_local_branch(&git, &top, "feat").await);
    }

    #[tokio::test]
    async fn a_worktree_whose_directory_is_already_gone_loses_its_record() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "gone");
        std::fs::remove_dir_all(&folder).unwrap();
        let git = git_for_tests();

        assert_eq!(remove_worktree(&git, &removal(&top, &folder)).await, Ok(()));
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
    }

    #[tokio::test]
    async fn another_directory_at_the_path_is_left_alone_and_only_the_record_goes() {
        let (scratch, top) = repository();
        let folder = linked(&scratch, &top, "moved");
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("theirs.txt"), "someone else's").unwrap();
        let git = git_for_tests();

        let outcome = remove_worktree(&git, &removal(&top, &folder)).await;

        assert_eq!(outcome, Ok(()));
        assert!(folder.join("theirs.txt").exists());
        assert_eq!(listed_on(&git, &top, &folder, None).await, Some(false));
    }

    #[tokio::test]
    async fn a_worktree_holding_another_is_refused_and_left_whole() {
        let (scratch, top) = repository();
        let outer = linked(&scratch, &top, "outer");
        let inner = outer.join("nested");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "inner",
                inner.to_str().unwrap(),
            ],
        );

        let refusal = remove_worktree(&git_for_tests(), &removal(&top, &outer))
            .await
            .unwrap_err();

        assert!(refusal.0.contains("holds the worktree"), "{refusal}");
        assert!(inner.exists());
    }
}
