//! Fetching from a remote, the branches it deleted pruned.

use std::path::Path;
use std::time::Duration;

use super::network_run::{NetworkFailure, succeed_on_network};

const FETCH_BOUND: Duration = Duration::from_secs(120);

/// `git fetch --prune` in `directory`, from `remote` or else the one git
/// takes by default.
pub(crate) async fn fetch(
    git: &Path,
    directory: &Path,
    remote: Option<&str>,
) -> Result<(), NetworkFailure> {
    fetch_within(FETCH_BOUND, git, directory, remote).await
}

async fn fetch_within(
    bound: Duration,
    git: &Path,
    directory: &Path,
    remote: Option<&str>,
) -> Result<(), NetworkFailure> {
    let mut asked = vec!["fetch", "--prune", "--quiet"];
    // A config can name a remote `--upload-pack=…`, which runs what it names.
    asked.extend(remote.into_iter().flat_map(|name| ["--", name]));
    succeed_on_network(bound, git, directory, &asked).await
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::super::GitRefusal;
    use super::super::test_repository::{git_for_tests, git_in, repository};
    use super::*;

    fn clone_of(upstream: &Path) -> std::path::PathBuf {
        let clone = upstream.with_file_name("clone");
        let (from, to) = (upstream.to_str().unwrap(), clone.to_str().unwrap());
        git_in(upstream, &["clone", "-q", from, to]);
        clone
    }

    fn remote_branches(clone: &Path) -> String {
        git_in(
            clone,
            &["for-each-ref", "--format=%(refname:short)", "refs/remotes"],
        )
    }

    #[tokio::test]
    async fn a_fetch_brings_the_remotes_new_branches_and_drops_those_it_deleted() {
        let (_scratch, upstream) = repository();
        git_in(&upstream, &["branch", "leaving"]);
        let clone = clone_of(&upstream);
        git_in(&upstream, &["branch", "-D", "leaving"]);
        git_in(&upstream, &["branch", "arriving"]);

        assert_eq!(fetch(&git_for_tests(), &clone, None).await, Ok(()));

        let listed = remote_branches(&clone);
        assert!(listed.contains("origin/arriving"), "{listed}");
        assert!(!listed.contains("origin/leaving"), "{listed}");
    }

    #[tokio::test]
    async fn a_fetch_of_one_remote_leaves_the_others_as_they_were() {
        let (_scratch, upstream) = repository();
        let clone = clone_of(&upstream);
        let from = upstream.to_str().unwrap();
        git_in(&clone, &["remote", "add", "fork", from]);
        git_in(&upstream, &["branch", "arriving"]);

        assert_eq!(fetch(&git_for_tests(), &clone, Some("fork")).await, Ok(()));

        let listed = remote_branches(&clone);
        assert!(listed.contains("fork/arriving"), "{listed}");
        assert!(!listed.contains("origin/arriving"), "{listed}");
    }

    #[tokio::test]
    async fn a_fetch_git_refuses_says_so_in_gits_words() {
        let (_scratch, top) = repository();
        git_in(&top, &["remote", "add", "origin", "/no/such/repository"]);

        let failure = fetch(&git_for_tests(), &top, None).await.unwrap_err();

        assert!(
            matches!(&failure, NetworkFailure::Refused(GitRefusal(words))
                if words.contains("/no/such/repository")),
            "{failure:?}"
        );
    }

    #[tokio::test]
    async fn a_remote_named_as_an_option_is_never_read_as_one() {
        let (_scratch, top) = repository();
        let ran = top.with_file_name("ran");
        let name = format!("--upload-pack=touch {};", ran.display());

        let failure = fetch(&git_for_tests(), &top, Some(&name)).await;

        assert!(failure.is_err());
        assert!(!ran.exists());
    }

    #[tokio::test]
    async fn a_remote_that_never_answers_is_given_up_on() {
        let scratch = scratch_dir("fetch");
        let git = write_script("sleep 60", &scratch.path().join("git")).unwrap();

        let failure = fetch_within(Duration::from_millis(200), &git, scratch.path(), None).await;

        assert_eq!(failure, Err(NetworkFailure::TimedOut));
    }

    #[tokio::test]
    async fn a_fetch_asks_for_no_password_on_a_terminal() {
        let scratch = scratch_dir("fetch");
        let asks = scratch.path().join("asks");
        let script = format!("echo \"$GIT_TERMINAL_PROMPT\" > '{}'", asks.display());
        let git = write_script(&script, &scratch.path().join("git")).unwrap();

        assert_eq!(fetch(&git, scratch.path(), None).await, Ok(()));

        assert_eq!(std::fs::read_to_string(asks).unwrap().trim(), "0");
    }
}
