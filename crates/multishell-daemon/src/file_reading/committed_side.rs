//! What a file tab diffs its file against, and the git runs that read it:
//! see Docs/design/files/modified-and-branch.md.

use std::path::Path;

use multishell_core::model::settings::DiffAlgorithm;

use crate::git::{ChangesSince, GitRefusal, output_of, run};
use crate::protocol::SessionExit;

/// Every line in context: git takes larger values, but 4294967296 wraps to none.
const WHOLE_FILE_CONTEXT: &str = "--unified=2147483647";

/// The commit the file on disk is diffed against, `HEAD` where `None`, the
/// file's size there, and whether a changed line says staged or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommittedSide {
    pub(crate) commit: Option<String>,
    pub(crate) size: Option<u64>,
    /// Not against an older commit than `HEAD`, whose changes the index holds too.
    pub(crate) marks_staging: bool,
}

/// One file's changes as git printed them, in the file's own bytes.
pub(crate) struct FilePatches {
    /// The commit against the file on disk: what a tab draws.
    pub(crate) on_disk: Vec<u8>,
    /// The commit against the index; `None` against an older commit.
    pub(crate) staged: Option<Vec<u8>>,
}

/// The merge base with the base branch for the worktree's own file, else
/// `HEAD`; `Err` where git cannot say which.
pub(crate) async fn resolved_side(
    git: &Path,
    directory: &Path,
    path: &str,
    since: &ChangesSince,
    is_own_repository: bool,
    is_gone: bool,
) -> Result<CommittedSide, GitRefusal> {
    let commit = match since {
        ChangesSince::BranchedFrom(base) if is_own_repository => {
            branch_commit(git, directory, base).await?
        }
        _ => None,
    };
    let size = committed_size(git, directory, path, commit.as_deref()).await?;
    if commit.is_none() || size.is_some() || !is_gone {
        return Ok(CommittedSide {
            marks_staging: commit.is_none(),
            commit,
            size,
        });
    }
    // Added by the branch and deleted, `HEAD`'s copy is shown removed, staging unmarked.
    let size = committed_size(git, directory, path, None).await?;
    Ok(CommittedSide {
        commit: None,
        size,
        marks_staging: false,
    })
}

/// `git merge-base HEAD <base>`; `None` with no commit yet or no history shared.
async fn branch_commit(
    git: &Path,
    directory: &Path,
    base: &str,
) -> Result<Option<String>, GitRefusal> {
    if !has_commits(git, directory).await? {
        return Ok(None);
    }
    let arguments = ["merge-base", "HEAD", base];
    let output = run(git, directory, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    let found = String::from_utf8_lossy(&output.standard_output)
        .trim()
        .to_owned();
    match output.exit {
        SessionExit::Code(0) if !found.is_empty() => Ok(Some(found)),
        // git's "no merge base" is a quiet exit 1.
        SessionExit::Code(1) if output.standard_error.is_empty() => Ok(None),
        _ => Err(GitRefusal::of(&output, &arguments)),
    }
}

async fn has_commits(git: &Path, directory: &Path) -> Result<bool, GitRefusal> {
    let output = run(
        git,
        directory,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
    )
    .await
    .map_err(|error| GitRefusal::unstarted(&error))?;
    Ok(output.succeeded())
}

/// The file's size in `commit`, else `HEAD`; `None` where it is not there or
/// there is no commit yet.
pub(crate) async fn committed_size(
    git: &Path,
    directory: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<u64>, GitRefusal> {
    let object = format!("{}:{path}", commit.unwrap_or("HEAD"));
    let arguments = ["--literal-pathspecs", "cat-file", "-s", object.as_str()];
    let output = run(git, directory, &arguments)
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
pub(crate) async fn committed_bytes(
    git: &Path,
    directory: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Vec<u8>, GitRefusal> {
    let object = format!("{}:{path}", commit.unwrap_or("HEAD"));
    let arguments = ["cat-file", "blob", object.as_str()];
    Ok(output_of(git, directory, &arguments).await?.standard_output)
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
pub(crate) async fn patches(
    git: &Path,
    directory: &Path,
    path: &str,
    commit: Option<&str>,
    algorithm: DiffAlgorithm,
) -> Result<FilePatches, GitRefusal> {
    let arguments = patch_arguments(algorithm);
    let run_against = |base: String, cached: bool| {
        let mut arguments = arguments.clone();
        if cached {
            arguments.push("--cached".to_owned());
        }
        arguments.extend([base, "--".to_owned(), path.to_owned()]);
        async move { output_of(git, directory, &arguments).await }
    };
    if let Some(commit) = commit {
        let on_disk = run_against(commit.to_owned(), false).await?;
        return Ok(FilePatches {
            on_disk: on_disk.standard_output,
            staged: None,
        });
    }
    let base = diff_base(git, directory).await?;
    let (on_disk, staged) = tokio::join!(run_against(base.clone(), false), run_against(base, true));
    Ok(FilePatches {
        on_disk: on_disk?.standard_output,
        staged: Some(staged?.standard_output),
    })
}

/// git's letter for what happened to the file since `commit`, else `HEAD`:
/// `A`, `M`, `D` or `T`; `None` where it is as committed or git has no such file.
/// `git diff` and not `diff-index`, which lists a file only touched.
pub(crate) async fn change_letter(
    git: &Path,
    directory: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<char>, GitRefusal> {
    let base = match commit {
        Some(commit) => commit.to_owned(),
        None => diff_base(git, directory).await?,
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
    let output = output_of(git, directory, &arguments).await?;
    Ok(output
        .standard_output
        .first()
        .map(|letter| char::from(*letter)))
}

/// `HEAD`, or the empty tree's id where `HEAD` is unborn.
async fn diff_base(git: &Path, directory: &Path) -> Result<String, GitRefusal> {
    if has_commits(git, directory).await? {
        return Ok("HEAD".to_owned());
    }
    let arguments = ["hash-object", "-t", "tree", "/dev/null"];
    let output = output_of(git, directory, &arguments).await?;
    Ok(String::from_utf8_lossy(&output.standard_output)
        .trim()
        .to_owned())
}

/// Whether git ignores the path; `Err` where it could not say.
pub(crate) async fn is_ignored(
    git: &Path,
    directory: &Path,
    path: &str,
) -> Result<bool, GitRefusal> {
    let arguments = ["check-ignore", "-q", "--", path];
    let output = run(git, directory, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    match output.exit {
        SessionExit::Code(0) => Ok(true),
        SessionExit::Code(1) => Ok(false),
        _ => Err(GitRefusal::of(&output, &arguments)),
    }
}
