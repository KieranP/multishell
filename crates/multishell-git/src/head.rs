//! Where `HEAD` is: its commit, its branch, and what to compare with before
//! its first commit.

use std::path::Path;

use multishell_subprocess::program_exit::ProgramExit;

use super::{GitRefusal, count_in, lines, output_of, run};

/// `None` before the first commit, `Err` where git could not say.
pub async fn head_commit(git: &Path, folder: &Path) -> Result<Option<String>, GitRefusal> {
    commit_at(git, folder, "HEAD").await
}

/// The commit `reference` is at, `None` where there is none of that name.
pub(crate) async fn commit_at(
    git: &Path,
    folder: &Path,
    reference: &str,
) -> Result<Option<String>, GitRefusal> {
    let arguments = ["rev-parse", "--verify", "--quiet", reference];
    let output = run(git, folder, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    match output.exit {
        ProgramExit::Code(0) => Ok(lines(&output.standard_output).into_iter().next()),
        ProgramExit::Code(1) => Ok(None),
        ProgramExit::Code(_) | ProgramExit::Signal(_) => Err(GitRefusal::of(&output, &arguments)),
    }
}

/// What a branch with no commit yet is compared with; its id depends on the
/// repository's hash.
pub(crate) async fn empty_tree(git: &Path, folder: &Path) -> Result<String, GitRefusal> {
    let arguments = ["hash-object", "-t", "tree", "/dev/null"];
    let output = output_of(git, folder, &arguments).await?;
    let tree = lines(&output.standard_output).into_iter().next();
    tree.ok_or_else(|| GitRefusal::of(&output, &arguments))
}

/// The branch checked out in `folder`, as a full ref: `Ok(None)` when
/// detached, `Err` when git could not say.
pub async fn current_branch_ref(git: &Path, folder: &Path) -> Result<Option<String>, GitRefusal> {
    let arguments = ["symbolic-ref", "-q", "HEAD"];
    let output = run(git, folder, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    // `-q` makes a detached HEAD exit 1 and say nothing.
    if output.exit == ProgramExit::Code(1) && output.standard_error.is_empty() {
        return Ok(None);
    }
    if !output.succeeded() {
        return Err(GitRefusal::of(&output, &arguments));
    }
    Ok(lines(&output.standard_output).into_iter().next())
}

/// How many commits `HEAD` holds that no branch, remote or tag does; `None`
/// where git could not say.
pub async fn commits_on_no_branch(git: &Path, folder: &Path) -> Option<usize> {
    let arguments = [
        "rev-list",
        "--count",
        "HEAD",
        "--not",
        "--branches",
        "--remotes",
        "--tags",
        "--",
    ];
    let output = output_of(git, folder, &arguments).await.ok()?;
    count_in(&output.standard_output)
}
