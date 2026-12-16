//! Pushing a branch, and what a remote lacks of it.
//! See Docs/design/services/create-and-merge.md.

use std::path::Path;
use std::time::Duration;

use super::network_run::{NetworkFailure, run_on_network, succeed_on_network};
use super::{LOCAL_PREFIX, count_in, output_of};
use crate::bounded_run::BoundedEnd;
use crate::protocol::SessionExit;

const PUSH_BOUND: Duration = Duration::from_secs(120);
const LOOKUP_BOUND: Duration = Duration::from_secs(30);
/// `ls-remote --exit-code`'s answer where nothing matched.
const NO_MATCHING_REF: i32 = 2;
/// The repository itself, as a branch following a local one names its remote.
const THIS_REPOSITORY: &str = ".";
/// Before a remote's name: a config can name one `--upload-pack=…`, which runs
/// what it names.
const END_OF_OPTIONS: &str = "--";

/// Whether `remote` has `branch` now, which a remote-tracking ref only says as
/// of the last fetch. `None` where it could not be asked.
pub(crate) async fn remote_has_branch(
    git: &Path,
    directory: &Path,
    remote: &str,
    branch: &str,
) -> Option<bool> {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    let asked = [
        "ls-remote",
        "--exit-code",
        "--heads",
        END_OF_OPTIONS,
        remote,
        &reference,
    ];
    match run_on_network(LOOKUP_BOUND, git, directory, &asked).await {
        Ok(BoundedEnd::Exited(output)) => match output.exit {
            SessionExit::Code(0) => Some(true),
            SessionExit::Code(NO_MATCHING_REF) => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// The remote the branch's pushes go to by its `pushRemote` or
/// `remote.pushDefault`; `None` where neither names one.
pub(crate) async fn configured_push_remote(
    git: &Path,
    directory: &Path,
    branch: &str,
) -> Option<String> {
    // Not `%(push:remotename)`: it falls back to the remote the branch follows.
    let of_branch = format!("branch.{branch}.pushRemote");
    match config_value(git, directory, &of_branch).await {
        Some(named) => Some(named),
        None => config_value(git, directory, "remote.pushDefault").await,
    }
}

/// The commits the local branch has past `tip`, those a push would send.
pub(crate) async fn commits_past(
    git: &Path,
    directory: &Path,
    branch: &str,
    tip: &str,
) -> Option<usize> {
    let range = format!("{tip}..{LOCAL_PREFIX}{branch}");
    let counted = output_of(git, directory, &["rev-list", "--count", &range, "--"]).await;
    count_in(&counted.ok()?.standard_output)
}

/// To `remote_branch`, which the branch follows from then on, but for a
/// triangular setup's, whose pulls would turn to where it pushes.
pub(crate) async fn push_branch(
    git: &Path,
    directory: &Path,
    branch: &str,
    remote: &str,
    remote_branch: &str,
) -> Result<(), NetworkFailure> {
    let followed = config_value(git, directory, &format!("branch.{branch}.remote"))
        .await
        .filter(|it| it != THIS_REPOSITORY);
    let pushed_to = configured_push_remote(git, directory, branch).await;
    let keeps_upstream =
        followed.is_some_and(|it| it != remote) && pushed_to.is_some_and(|it| it == remote);
    let references = format!("{LOCAL_PREFIX}{branch}:{LOCAL_PREFIX}{remote_branch}");
    let mut asked = vec!["push", "--quiet"];
    if !keeps_upstream {
        asked.push("--set-upstream");
    }
    asked.extend([END_OF_OPTIONS, remote, &references]);
    succeed_on_network(PUSH_BOUND, git, directory, &asked).await
}

async fn config_value(git: &Path, directory: &Path, key: &str) -> Option<String> {
    let output = output_of(git, directory, &["config", "--get", key]).await;
    let value = String::from_utf8_lossy(&output.ok()?.standard_output)
        .trim()
        .to_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::super::test_repository::{add_remote, git_for_tests, git_in, repository, try_git};
    use super::*;

    async fn push(top: &Path, remote: &str, remote_branch: &str) -> Result<(), NetworkFailure> {
        push_branch(&git_for_tests(), top, "feat", remote, remote_branch).await
    }

    fn followed_by_feat(top: &Path) -> String {
        let format = "--format=%(upstream:short)";
        git_in(top, &["for-each-ref", format, "refs/heads/feat"])
    }

    #[tokio::test]
    async fn a_push_goes_to_the_name_given_and_the_branch_follows_it_from_then_on() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["branch", "-q", "--no-track", "feat"]);

        assert_eq!(push(&top, "origin", "kp/feat").await, Ok(()));

        assert_eq!(followed_by_feat(&top), "origin/kp/feat");
        let pushed = git_in(&top, &["ls-remote", "origin", "refs/heads/kp/feat"]);
        assert!(pushed.starts_with(&git_in(&top, &["rev-parse", "feat"])));
    }

    #[tokio::test]
    async fn a_push_to_a_fork_named_for_pushes_keeps_what_the_branch_follows() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        add_remote(&top, "fork");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        git_in(&top, &["config", "remote.pushDefault", "fork"]);

        assert_eq!(push(&top, "fork", "feat").await, Ok(()));
        assert_eq!(followed_by_feat(&top), "origin/feat");

        git_in(&top, &["config", "branch.feat.remote", THIS_REPOSITORY]);
        assert_eq!(push(&top, "fork", "feat").await, Ok(()));
        assert_eq!(followed_by_feat(&top), "fork/feat");
    }

    #[tokio::test]
    async fn a_push_the_remote_refuses_fails_in_gits_words() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["branch", "-q", "feat"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
        git_in(&top, &["push", "-q", "origin", "main:feat"]);

        let refused = push(&top, "origin", "feat").await.unwrap_err();

        assert!(
            matches!(&refused, NetworkFailure::Refused(words) if words.0.contains("rejected")),
            "{refused:?}"
        );
    }

    #[tokio::test]
    async fn a_remote_says_what_it_has_now_whatever_was_last_fetched() {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["push", "-q", "origin", "main:feat"]);
        git_in(&top, &["update-ref", "-d", "refs/remotes/origin/feat"]);
        git_in(&top, &["remote", "add", "gone", "/no/such/repository"]);
        let git = git_for_tests();

        assert_eq!(
            remote_has_branch(&git, &top, "origin", "feat").await,
            Some(true)
        );
        assert_eq!(
            remote_has_branch(&git, &top, "origin", "fea").await,
            Some(false)
        );
        assert_eq!(remote_has_branch(&git, &top, "gone", "feat").await, None);
    }

    #[tokio::test]
    async fn a_remote_named_as_an_option_is_never_read_as_one() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "-q", "feat"]);
        let ran = top.with_file_name("ran");
        for option in ["--upload-pack", "--receive-pack", "--exec"] {
            let name = format!("{option}=touch {};", ran.display());
            try_git(&top, &["config", &format!("remote.{name}.url"), "."]);

            let _answer = remote_has_branch(&git_for_tests(), &top, &name, "feat").await;
            let _refused = push(&top, &name, "feat").await;

            assert!(!ran.exists(), "{option}");
        }
    }

    #[tokio::test]
    async fn the_push_remote_is_the_branchs_own_then_the_repositorys_default() {
        let (_scratch, top) = repository();
        let git = git_for_tests();
        git_in(&top, &["config", "branch.feat.remote", "upstream"]);
        assert_eq!(configured_push_remote(&git, &top, "feat").await, None);

        git_in(&top, &["config", "remote.pushDefault", "fork"]);
        let by_default = configured_push_remote(&git, &top, "feat").await;
        git_in(&top, &["config", "branch.feat.pushRemote", "mine"]);
        let by_branch = configured_push_remote(&git, &top, "feat").await;

        assert_eq!(by_default.as_deref(), Some("fork"));
        assert_eq!(by_branch.as_deref(), Some("mine"));
    }
}
