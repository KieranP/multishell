//! The branches a worktree is made on and left behind with: the default
//! branch a new one starts at, a start point's full ref, and deletion.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{GitRefusal, lines, output_of, run};
use crate::protocol::SessionExit;

const LOCAL_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";
const ORIGIN_HEAD: &str = "refs/remotes/origin/HEAD";

/// How a branch left behind by a removal is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchDeletion {
    /// As `git branch -d`: refused while it holds commits no other branch has.
    Merged,
    /// As `git branch -D`.
    Forced,
}

/// The full ref of the project's default branch: the override, else what the
/// clone recorded as origin's, else main or master, a remote's copy first.
pub(crate) async fn default_branch(
    git: &Path,
    project: &Path,
    override_name: Option<&str>,
) -> Option<String> {
    let arguments = [
        "for-each-ref",
        "--format=%(refname)%00%(symref)",
        "refs/heads",
        "refs/remotes",
    ];
    let output = output_of(git, project, &arguments).await.ok()?;
    let refs: HashMap<String, String> = lines(&output.standard_output)
        .into_iter()
        .map(|line| match line.split_once('\0') {
            Some((name, target)) => (name.to_owned(), target.to_owned()),
            None => (line, String::new()),
        })
        .collect();
    let origin_head = refs.get(ORIGIN_HEAD).filter(|it| !it.is_empty()).cloned();
    candidate_refs(override_name, origin_head)
        .into_iter()
        .find(|candidate| refs.contains_key(candidate))
}

/// The default branch's short name, as a branch of this repository is named.
pub(crate) async fn default_branch_name(git: &Path, project: &Path) -> Option<String> {
    let reference = default_branch(git, project, None).await?;
    let name = reference.strip_prefix(LOCAL_PREFIX).or_else(|| {
        reference
            .strip_prefix(REMOTE_PREFIX)?
            .split_once('/')
            .map(|(_, name)| name)
    })?;
    Some(name.to_owned())
}

/// In order; a remote-tracking ref beats a local branch of the same name, and
/// an override falls back to no default at all.
fn candidate_refs(override_name: Option<&str>, origin_head: Option<String>) -> Vec<String> {
    let mut refs: Vec<String> = Vec::new();
    let mut add = |reference: String| {
        if !refs.contains(&reference) {
            refs.push(reference);
        }
    };
    if let Some(name) = override_name.map(str::trim).filter(|it| !it.is_empty()) {
        add(format!("{REMOTE_PREFIX}origin/{name}"));
        add(format!("{LOCAL_PREFIX}{name}"));
        add(format!("{REMOTE_PREFIX}{name}"));
        return refs;
    }
    if let Some(target) = origin_head {
        add(target);
    }
    add(format!("{REMOTE_PREFIX}origin/main"));
    add(format!("{REMOTE_PREFIX}origin/master"));
    add(format!("{LOCAL_PREFIX}main"));
    add(format!("{LOCAL_PREFIX}master"));
    refs
}

/// A local branch git would refuse a new `branch` beside: the same name, or
/// one a folder of the other. macOS's disk compares case folded.
pub(crate) async fn branch_blocking(git: &Path, project: &Path, branch: &str) -> Option<String> {
    let arguments = ["for-each-ref", "--format=%(refname:short)", "refs/heads"];
    let output = output_of(git, project, &arguments).await.ok()?;
    let spelling = |name: &str| match cfg!(target_os = "macos") {
        true => name.to_lowercase(),
        false => name.to_owned(),
    };
    let wanted = spelling(branch);
    lines(&output.standard_output).into_iter().find(|existing| {
        let held = spelling(existing);
        held == wanted
            || held.starts_with(&format!("{wanted}/"))
            || wanted.starts_with(&format!("{held}/"))
    })
}

pub(crate) async fn branch_tip(git: &Path, project: &Path, branch: &str) -> Option<String> {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    let output = output_of(
        git,
        project,
        &["rev-parse", "--verify", "--quiet", &reference],
    )
    .await
    .ok()?;
    lines(&output.standard_output).into_iter().next()
}

pub(crate) async fn has_local_branch(git: &Path, project: &Path, branch: &str) -> bool {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    run(
        git,
        project,
        &["rev-parse", "--verify", "--quiet", &reference],
    )
    .await
    .is_ok_and(|output| output.succeeded())
}

/// A start point named short, as a local branch, else a remote's, else as
/// typed: a tag named `main` would otherwise win the short form.
pub(crate) async fn start_point_ref(git: &Path, project: &Path, name: &str) -> String {
    for prefix in [LOCAL_PREFIX, REMOTE_PREFIX] {
        let reference = format!("{prefix}{name}");
        let exists = run(
            git,
            project,
            &["show-ref", "--verify", "--quiet", &reference],
        )
        .await
        .is_ok_and(|output| output.succeeded());
        if exists {
            return reference;
        }
    }
    name.to_owned()
}

/// The branch the project's own checkout is on, as a full ref: `Ok(None)`
/// when detached, `Err` when git could not say.
pub(crate) async fn current_branch_ref(
    git: &Path,
    project: &Path,
) -> Result<Option<String>, GitRefusal> {
    let arguments = ["symbolic-ref", "-q", "HEAD"];
    let output = run(git, project, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    // `-q` makes a detached HEAD exit 1 and say nothing.
    if output.exit == SessionExit::Code(1) && output.standard_error.is_empty() {
        return Ok(None);
    }
    if !output.succeeded() {
        return Err(GitRefusal::of(&output, &arguments));
    }
    Ok(lines(&output.standard_output).into_iter().next())
}

pub(crate) async fn delete_branch(
    git: &Path,
    project: &Path,
    branch: &str,
    deletion: BranchDeletion,
) -> Result<(), GitRefusal> {
    let flag = match deletion {
        BranchDeletion::Merged => "-d",
        BranchDeletion::Forced => "-D",
    };
    output_of(git, project, &["branch", flag, "--", branch])
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    #[test]
    fn an_override_is_tried_on_origin_then_locally_and_nothing_else() {
        assert_eq!(
            candidate_refs(Some(" trunk "), Some("refs/remotes/origin/main".to_owned())),
            [
                "refs/remotes/origin/trunk",
                "refs/heads/trunk",
                "refs/remotes/trunk"
            ]
        );
    }

    #[test]
    fn with_no_override_origins_own_default_leads_then_main_and_master() {
        assert_eq!(
            candidate_refs(None, Some("refs/remotes/origin/develop".to_owned())),
            [
                "refs/remotes/origin/develop",
                "refs/remotes/origin/main",
                "refs/remotes/origin/master",
                "refs/heads/main",
                "refs/heads/master"
            ]
        );
    }

    #[tokio::test]
    async fn a_repository_on_main_has_main_as_its_default_branch() {
        let (_scratch, top) = repository();
        assert_eq!(
            default_branch(&git_for_tests(), &top, None)
                .await
                .as_deref(),
            Some("refs/heads/main")
        );
        assert_eq!(
            default_branch(&git_for_tests(), &top, Some("nope")).await,
            None
        );
    }

    #[tokio::test]
    async fn a_short_start_point_names_the_local_branch_before_a_tag() {
        let (_scratch, top) = repository();
        git_in(&top, &["tag", "main"]);
        let git = git_for_tests();

        assert_eq!(start_point_ref(&git, &top, "main").await, "refs/heads/main");
        assert_eq!(start_point_ref(&git, &top, "v1").await, "v1");
    }

    #[tokio::test]
    async fn an_unmerged_branch_is_kept_by_a_safe_deletion_and_taken_by_a_forced_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "side"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "only here"]);
        git_in(&top, &["checkout", "-q", "main"]);
        let git = git_for_tests();

        let refusal = delete_branch(&git, &top, "side", BranchDeletion::Merged).await;
        assert!(refusal.unwrap_err().0.contains("not fully merged"));
        assert!(has_local_branch(&git, &top, "side").await);
        delete_branch(&git, &top, "side", BranchDeletion::Forced)
            .await
            .unwrap();
        assert!(!has_local_branch(&git, &top, "side").await);
        assert_eq!(
            current_branch_ref(&git, &top).await,
            Ok(Some("refs/heads/main".to_owned()))
        );
    }

    #[tokio::test]
    async fn a_branch_the_name_is_or_would_nest_with_blocks_a_new_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "feat"]);
        let git = git_for_tests();

        assert_eq!(
            branch_blocking(&git, &top, "feat").await,
            Some("feat".to_owned())
        );
        assert_eq!(
            branch_blocking(&git, &top, "feat/tabs").await,
            Some("feat".to_owned())
        );
        assert_eq!(branch_blocking(&git, &top, "fea").await, None);
        assert_eq!(branch_blocking(&git, &top, "feature").await, None);
    }
}
