//! Where `HEAD` is: its commit, its branch, and what to compare with before
//! its first commit.

use std::path::Path;

use multishell_subprocess::program_exit::ProgramExit;

use super::output_text::first_line;
use super::{GitRefusal, count_in, output_of, run};

/// `None` before the first commit, `Err` where git could not say.
pub async fn head_commit(git: &Path, folder: &Path) -> Result<Option<String>, GitRefusal> {
    object_id(git, folder, "HEAD").await
}

/// The id of the object `name` leads to, a ref or a path in a commit; `None` where there is none.
pub(crate) async fn object_id(
    git: &Path,
    folder: &Path,
    name: &str,
) -> Result<Option<String>, GitRefusal> {
    let arguments = ["rev-parse", "--verify", "--quiet", name];
    let output = run(git, folder, &arguments).await?;
    match output.exit {
        ProgramExit::Code(0) => Ok(first_line(&output.standard_output)),
        ProgramExit::Code(1) => Ok(None),
        ProgramExit::Code(_) | ProgramExit::Signal(_) => Err(GitRefusal::of(&output, &arguments)),
    }
}

/// What a branch with no commit yet is compared with; its id depends on the
/// repository's hash.
pub(crate) async fn empty_tree(git: &Path, folder: &Path) -> Result<String, GitRefusal> {
    let arguments = ["hash-object", "-t", "tree", "/dev/null"];
    let output = output_of(git, folder, &arguments).await?;
    let tree = first_line(&output.standard_output);
    tree.ok_or_else(|| GitRefusal::of(&output, &arguments))
}

/// The branch checked out in `folder`, as a full ref: `Ok(None)` when
/// detached, `Err` when git could not say.
pub async fn current_branch_ref(git: &Path, folder: &Path) -> Result<Option<String>, GitRefusal> {
    let arguments = ["symbolic-ref", "-q", "HEAD"];
    let output = run(git, folder, &arguments).await?;
    // `-q` makes a detached HEAD exit 1 and say nothing.
    if output.exit == ProgramExit::Code(1) && output.standard_error.is_empty() {
        return Ok(None);
    }
    if !output.succeeded() {
        return Err(GitRefusal::of(&output, &arguments));
    }
    Ok(first_line(&output.standard_output))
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
