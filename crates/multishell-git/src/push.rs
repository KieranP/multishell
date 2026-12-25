//! Pushing a branch, and what a remote lacks of it.
//! See docs/design/services/create-and-merge.md.

use std::path::Path;
use std::time::Duration;

use multishell_subprocess::bounded_run::BoundedEnd;
use multishell_subprocess::program_exit::ProgramExit;

use super::branch_upstreams::THIS_REPOSITORY;
use super::network_run::{NetworkFailure, run_on_network, succeed_on_network};
use super::remotes::NOTHING_SET_EXIT;
use super::{GitRefusal, LOCAL_PREFIX, count_in, output_of, run};

const PUSH_BOUND: Duration = Duration::from_secs(120);
const LOOKUP_BOUND: Duration = Duration::from_secs(30);
/// `ls-remote --exit-code`'s answer where nothing matched.
const NO_MATCHING_REF: i32 = 2;
/// Before a remote's name: a config can name one `--upload-pack=…`, which runs
/// what it names.
const END_OF_OPTIONS: &str = "--";

/// Whether `remote` has `branch` now, which a remote-tracking ref only says as
/// of the last fetch. `None` where it could not be asked.
pub async fn remote_has_branch(
    git: &Path,
    folder: &Path,
    remote: &str,
    branch: &str,
) -> Option<bool> {
    let reference = format!("{LOCAL_PREFIX}{branch}");
    let arguments = [
        "ls-remote",
        "--exit-code",
        "--heads",
        END_OF_OPTIONS,
        remote,
        &reference,
    ];
    match run_on_network(LOOKUP_BOUND, git, folder, &arguments).await {
        Ok(BoundedEnd::Exited(output)) => match output.exit {
            ProgramExit::Code(0) => Some(true),
            ProgramExit::Code(NO_MATCHING_REF) => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// The remote the branch's pushes go to by its `pushRemote` or
/// `remote.pushDefault`; `Ok(None)` where neither names one.
pub async fn configured_push_remote(
    git: &Path,
    folder: &Path,
    branch: &str,
) -> Result<Option<String>, GitRefusal> {
    // Not `%(push:remotename)`: it falls back to the remote the branch follows.
    let of_branch = format!("branch.{branch}.pushRemote");
    match config_value(git, folder, &of_branch).await? {
        Some(named) => Ok(Some(named)),
        None => config_value(git, folder, "remote.pushDefault").await,
    }
}

/// The commits the local branch has past `tip`, those a push would send.
pub async fn commits_past(git: &Path, folder: &Path, branch: &str, tip: &str) -> Option<usize> {
    let range = format!("{tip}..{LOCAL_PREFIX}{branch}");
    let counted = output_of(git, folder, &["rev-list", "--count", &range, "--"]).await;
    count_in(&counted.ok()?.standard_output)
}

/// To `remote_branch`, which the branch then follows unless its setup is
/// triangular. Nothing is pushed where git cannot say which it is.
pub async fn push_branch(
    git: &Path,
    folder: &Path,
    branch: &str,
    remote: &str,
    remote_branch: &str,
) -> Result<(), NetworkFailure> {
    let followed = config_value(git, folder, &format!("branch.{branch}.remote"))
        .await?
        .filter(|it| it != THIS_REPOSITORY);
    let pushed_to = configured_push_remote(git, folder, branch).await?;
    let keeps_upstream =
        followed.is_some_and(|it| it != remote) && pushed_to.is_some_and(|it| it == remote);
    let references = format!("{LOCAL_PREFIX}{branch}:{LOCAL_PREFIX}{remote_branch}");
    let mut arguments = vec!["push", "--quiet"];
    if !keeps_upstream {
        arguments.push("--set-upstream");
    }
    arguments.extend([END_OF_OPTIONS, remote, &references]);
    succeed_on_network(PUSH_BOUND, git, folder, &arguments).await
}

/// `Ok(None)` where nothing sets `key`, `Err` where git could not say.
async fn config_value(git: &Path, folder: &Path, key: &str) -> Result<Option<String>, GitRefusal> {
    let arguments = ["config", "--get", key];
    let output = run(git, folder, &arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if !output.succeeded() && output.exit != NOTHING_SET_EXIT {
        return Err(GitRefusal::of(&output, &arguments));
    }
    let value = String::from_utf8_lossy(&output.standard_output)
        .trim()
        .to_owned();
    Ok((!value.is_empty()).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::super::test_repository::{
        add_remote, git_for_tests, git_in, logging_git, repository, try_git,
    };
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
    async fn a_branch_that_follows_the_trunk_follows_its_own_once_pushed_to_either_remote() {
        for remote in ["origin", "fork"] {
            let (_scratch, top) = repository();
            add_remote(&top, "origin");
            add_remote(&top, "fork");
            git_in(&top, &["push", "-q", "origin", "main"]);
            git_in(&top, &["branch", "-q", "--track", "feat", "origin/main"]);

            assert_eq!(push(&top, remote, "feat").await, Ok(()));

            assert_eq!(followed_by_feat(&top), format!("{remote}/feat"));
        }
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
    async fn a_push_is_not_made_while_git_cannot_read_which_remote_the_branch_uses() {
        for key in ["branch.feat.remote", "pushRemote", "pushDefault"] {
            let (scratch, top) = repository();
            add_remote(&top, "origin");
            add_remote(&top, "fork");
            git_in(&top, &["branch", "-q", "feat"]);
            git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
            git_in(&top, &["config", "remote.pushDefault", "fork"]);
            let unread = logging_git(
                scratch.path(),
                &format!("case \"$*\" in *{key}*) exit 128;; esac\nexec \"$GIT\" \"$@\""),
            );

            let refused = push_branch(&unread, &top, "feat", "fork", "feat").await;

            assert!(
                matches!(refused, Err(NetworkFailure::Refused(_))),
                "{key}: {refused:?}"
            );
            assert_eq!(followed_by_feat(&top), "origin/feat", "{key}");
            assert_eq!(git_in(&top, &["ls-remote", "fork"]), "", "{key}");
        }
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
            matches!(&refused, NetworkFailure::Refused(refusal)
                if refusal.to_string().contains("rejected")),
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
        assert_eq!(configured_push_remote(&git, &top, "feat").await, Ok(None));

        git_in(&top, &["config", "remote.pushDefault", "fork"]);
        let by_default = configured_push_remote(&git, &top, "feat").await;
        git_in(&top, &["config", "branch.feat.pushRemote", "mine"]);
        let by_branch = configured_push_remote(&git, &top, "feat").await;

        assert_eq!(by_default, Ok(Some("fork".to_owned())));
        assert_eq!(by_branch, Ok(Some("mine".to_owned())));
    }
}
