//! What a branch's reflog says of where it was made and what it has held.

use std::path::Path;

use super::{GitRefusal, LOCAL_PREFIX, REMOTE_PREFIX, lines, output_of};

/// What git writes as a branch is made: `branch: Created from origin/feat`.
const CREATED_FROM: &str = "branch: Created from ";

/// Every commit the branch has pointed at, as far back as its reflog goes.
pub(crate) async fn tips_held(
    git: &Path,
    project: &Path,
    branch: &str,
) -> Result<Vec<String>, GitRefusal> {
    entries(git, project, branch, "%H").await
}

/// What the branch was made from, as `git branch` was given it, `origin/feat`
/// say; `None` where its reflog does not go back to its making.
pub(crate) async fn start_point(
    git: &Path,
    project: &Path,
    branch: &str,
) -> Result<Option<String>, GitRefusal> {
    let subjects = entries(git, project, branch, "%gs").await?;
    Ok(subjects
        .last()
        .and_then(|oldest| oldest.strip_prefix(CREATED_FROM))
        .map(|made_from| {
            made_from
                .strip_prefix(REMOTE_PREFIX)
                .unwrap_or(made_from)
                .to_owned()
        }))
}

async fn entries(
    git: &Path,
    project: &Path,
    branch: &str,
    format: &str,
) -> Result<Vec<String>, GitRefusal> {
    let arguments = [
        "reflog".to_owned(),
        "show".to_owned(),
        format!("--format={format}"),
        format!("{LOCAL_PREFIX}{branch}"),
        "--".to_owned(),
    ];
    let output = output_of(git, project, &arguments).await?;
    Ok(lines(&output.standard_output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    #[tokio::test]
    async fn a_branch_names_what_it_was_made_from_and_each_commit_it_held() {
        let (_scratch, top) = repository();
        let first = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/theirs", "HEAD"]);
        git_in(
            &top,
            &[
                "branch",
                "-q",
                "--no-track",
                "mine",
                "refs/remotes/origin/theirs",
            ],
        );
        git_in(&top, &["checkout", "-q", "mine"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "second"]);
        let second = git_in(&top, &["rev-parse", "HEAD"]);
        let git = git_for_tests();

        assert_eq!(
            start_point(&git, &top, "mine").await.unwrap().as_deref(),
            Some("origin/theirs")
        );
        assert_eq!(
            tips_held(&git, &top, "mine").await.unwrap(),
            [second, first]
        );
    }
}
