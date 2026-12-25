//! What a file tab diffs its file against, and the git runs that read it:
//! see docs/design/files/modified-and-branch.md.

use std::path::Path;

use multishell_core::model::settings::DiffAlgorithm;

use super::head::{empty_tree, head_commit};
use super::merge_base::merge_base;
use super::{ChangesSince, GitRefusal, output_of, run};

/// Every line in context: git takes larger values, but 4294967296 wraps to none.
const WHOLE_FILE_CONTEXT: &str = "--unified=2147483647";

/// The commit the file on disk is diffed against, `HEAD` where `None`, the
/// file's size there, and whether a changed line says staged or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommittedSide {
    pub commit: Option<String>,
    pub size: Option<u64>,
    /// Not against an older commit than `HEAD`, whose changes the index holds too.
    pub marks_staging: bool,
}

/// One file's changes as git printed them, in the file's own bytes.
pub struct FilePatches {
    /// The commit against the file on disk: what a tab draws.
    pub on_disk: Vec<u8>,
    /// The commit against the index; `None` against an older commit.
    pub staged: Option<Vec<u8>>,
}

/// The merge base with the base branch for the worktree's own file, else
/// `HEAD`; `Err` where git cannot say which.
pub async fn resolved_side(
    git: &Path,
    folder: &Path,
    path: &str,
    since: &ChangesSince,
    is_own_repository: bool,
    is_gone: bool,
) -> Result<CommittedSide, GitRefusal> {
    let commit = match since {
        ChangesSince::BranchedFrom(base) if is_own_repository => {
            branch_commit(git, folder, base).await?
        }
        _ => None,
    };
    let size = committed_size(git, folder, path, commit.as_deref()).await?;
    if commit.is_none() || size.is_some() || !is_gone {
        return Ok(CommittedSide {
            marks_staging: commit.is_none(),
            commit,
            size,
        });
    }
    // Added by the branch and deleted, `HEAD`'s copy is shown removed, staging unmarked.
    let size = committed_size(git, folder, path, None).await?;
    Ok(CommittedSide {
        commit: None,
        size,
        marks_staging: false,
    })
}

/// The merge base with `base`; `None` where that is `HEAD`, whose staging the index
/// tells exactly, or where no history is shared.
async fn branch_commit(
    git: &Path,
    folder: &Path,
    base: &str,
) -> Result<Option<String>, GitRefusal> {
    let (found, head) = tokio::try_join!(merge_base(git, folder, base), head_commit(git, folder))?;
    Ok(found.filter(|found| Some(found) != head.as_ref()))
}

/// The file's size in `commit`, else `HEAD`; `None` where it is not there or
/// there is no commit yet.
async fn committed_size(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<u64>, GitRefusal> {
    object_size(git, folder, &committed_object(path, commit)).await
}

fn committed_object(path: &str, commit: Option<&str>) -> String {
    format!("{}:{path}", commit.unwrap_or("HEAD"))
}

/// `None` where git has no object of that name.
async fn object_size(git: &Path, folder: &Path, object: &str) -> Result<Option<u64>, GitRefusal> {
    let arguments = ["--literal-pathspecs", "cat-file", "-s", object];
    let output = run(git, folder, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if output.succeeded() {
        let size = String::from_utf8_lossy(&output.standard_output)
            .trim()
            .parse()
            .map_err(|_| GitRefusal::of(&output, &arguments))?;
        return Ok(Some(size));
    }
    // A missing path or an unborn `HEAD` both say the object is not valid.
    let said = String::from_utf8_lossy(&output.standard_error);
    let is_missing = said.contains("does not exist")
        || said.contains("exists on disk, but not in")
        || said.contains("Not a valid object name")
        || said.contains("invalid object name");
    match is_missing {
        true => Ok(None),
        false => Err(GitRefusal::of(&output, &arguments)),
    }
}

/// The committed copy's bytes, in `commit` or `HEAD`.
pub async fn committed_bytes(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Vec<u8>, GitRefusal> {
    object_bytes(git, folder, &committed_object(path, commit)).await
}

pub async fn object_bytes(git: &Path, folder: &Path, object: &str) -> Result<Vec<u8>, GitRefusal> {
    let arguments = ["cat-file", "blob", object];
    Ok(output_of(git, folder, &arguments).await?.standard_output)
}

/// git's copy of a file gone from disk, by the name git knows it by.
pub struct StoredCopy {
    pub object: String,
    pub size: u64,
}

/// The index's copy, else `HEAD`'s; `None` too where git could not say.
pub async fn stored_copy(git: &Path, folder: &Path, path: &str) -> Option<StoredCopy> {
    // `:0:`, as `:1:notes.txt` alone names stage one of `notes.txt`.
    for object in [format!(":0:{path}"), committed_object(path, None)] {
        if let Ok(Some(size)) = object_size(git, folder, &object).await {
            return Some(StoredCopy { object, size });
        }
    }
    None
}

/// The fixed settings keep a user's config out of the parser, and the algorithm
/// is the badge's, so the tab counts alike.
fn patch_arguments(algorithm: DiffAlgorithm) -> Vec<String> {
    [
        "-c",
        "diff.suppressBlankEmpty=false",
        "--no-optional-locks",
        "--literal-pathspecs",
        "diff-index",
        "-p",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain([
        format!("--diff-algorithm={}", algorithm.git_name()),
        "--src-prefix=a/".to_owned(),
        "--dst-prefix=b/".to_owned(),
        WHOLE_FILE_CONTEXT.to_owned(),
    ])
    .collect()
}

/// Against `commit`, else `HEAD` or the empty tree with the index's diff
/// beside it; `diff-index` writes nothing to the index.
pub async fn patches(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
    algorithm: DiffAlgorithm,
) -> Result<FilePatches, GitRefusal> {
    let arguments = patch_arguments(algorithm);
    let run_against = |base: String, is_staged: bool| {
        let mut arguments = arguments.clone();
        if is_staged {
            arguments.push("--cached".to_owned());
        }
        arguments.extend([base, "--".to_owned(), path.to_owned()]);
        async move { output_of(git, folder, &arguments).await }
    };
    if let Some(commit) = commit {
        let on_disk = run_against(commit.to_owned(), false).await?;
        return Ok(FilePatches {
            on_disk: on_disk.standard_output,
            staged: None,
        });
    }
    let base = diff_base(git, folder).await?;
    let (on_disk, staged) = tokio::join!(run_against(base.clone(), false), run_against(base, true));
    Ok(FilePatches {
        on_disk: on_disk?.standard_output,
        staged: Some(staged?.standard_output),
    })
}

/// git's letter for the file since `commit`, else `HEAD`; `None` where it is as committed or git
/// has none. `git diff`, as `diff-index` lists a file only touched.
pub async fn change_letter(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<char>, GitRefusal> {
    let base = match commit {
        Some(commit) => commit.to_owned(),
        None => diff_base(git, folder).await?,
    };
    let arguments = [
        "--no-optional-locks",
        "--literal-pathspecs",
        "diff",
        "--name-status",
        "--no-ext-diff",
        "--no-renames",
        base.as_str(),
        "--",
        path,
    ];
    let output = output_of(git, folder, &arguments).await?;
    Ok(output
        .standard_output
        .first()
        .map(|letter| char::from(*letter)))
}

/// `HEAD`, or the empty tree's id where `HEAD` is unborn.
async fn diff_base(git: &Path, folder: &Path) -> Result<String, GitRefusal> {
    if head_commit(git, folder).await?.is_some() {
        return Ok("HEAD".to_owned());
    }
    empty_tree(git, folder).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{commit_file, git_for_tests, git_in, repository};

    #[tokio::test]
    async fn a_worktrees_own_file_counts_from_the_merge_base_and_a_submodules_from_head() {
        let (_scratch, top) = repository();
        commit_file(&top, "a.txt", "one\n");
        let forked_at = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        commit_file(&top, "a.txt", "one\ntwo\n");
        let since = ChangesSince::BranchedFrom("refs/heads/main".to_owned());
        let git = git_for_tests();

        let own = resolved_side(&git, &top, "a.txt", &since, true, false).await;
        let submodules = resolved_side(&git, &top, "a.txt", &since, false, false).await;

        assert_eq!(
            own,
            Ok(CommittedSide {
                commit: Some(forked_at),
                size: Some(4),
                marks_staging: false,
            })
        );
        assert_eq!(
            submodules,
            Ok(CommittedSide {
                commit: None,
                size: Some(8),
                marks_staging: true,
            })
        );
    }

    #[tokio::test]
    async fn a_file_named_like_an_index_stage_is_read_by_its_own_name() {
        let (_scratch, top) = repository();
        commit_file(&top, "1:notes.txt", "mine\n");
        let git = git_for_tests();

        let copy = stored_copy(&git, &top, "1:notes.txt").await.unwrap();

        assert_eq!(copy.size, 5);
        assert_eq!(
            object_bytes(&git, &top, &copy.object).await.unwrap(),
            b"mine\n"
        );
    }

    #[tokio::test]
    async fn a_new_file_before_the_first_commit_is_diffed_against_an_empty_tree() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "--orphan", "unborn"]);
        std::fs::write(top.join("a.txt"), "one\n").unwrap();
        git_in(&top, &["add", "a.txt"]);
        let git = git_for_tests();

        let letter = change_letter(&git, &top, "a.txt", None).await;
        let patches = patches(&git, &top, "a.txt", None, DiffAlgorithm::default())
            .await
            .unwrap();

        assert_eq!(letter, Ok(Some('A')));
        assert!(patches.on_disk.ends_with(b"+one\n"));
        assert_eq!(patches.staged, Some(patches.on_disk));
    }
}
