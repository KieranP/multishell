//! A git run that waits on a network, so it takes no password and is given up
//! on: a fetch, a push, or a look at what a remote has.

use std::path::Path;
use std::time::Duration;

use multishell_subprocess::bounded_run::{BoundedEnd, run_bounded};

use super::GitRefusal;
use super::git_run::GitRun;

/// Before a remote's name: a config can name one `--upload-pack=…`, which runs
/// what it names.
pub(super) const END_OF_OPTIONS: &str = "--";

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum NetworkFailure {
    #[error(transparent)]
    Refused(#[from] GitRefusal),
    #[error("the remote did not answer in time")]
    TimedOut,
}

pub(super) async fn run_on_network(
    bound: Duration,
    git: &Path,
    folder: &Path,
    arguments: &[&str],
) -> Result<BoundedEnd, GitRefusal> {
    let mut run = GitRun::of(arguments);
    run.set_variable("GIT_TERMINAL_PROMPT", "0");
    let ran = run_bounded(&run.launch(git, folder), bound).await;
    ran.map_err(GitRefusal::of_run_error)
}

/// `run_on_network` where only its success matters.
pub(super) async fn succeed_on_network(
    bound: Duration,
    git: &Path,
    folder: &Path,
    arguments: &[&str],
) -> Result<(), NetworkFailure> {
    match run_on_network(bound, git, folder, arguments).await {
        Ok(BoundedEnd::Exited(output)) if output.succeeded() => Ok(()),
        Ok(BoundedEnd::Exited(output)) => {
            Err(NetworkFailure::Refused(GitRefusal::of(&output, arguments)))
        }
        Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) => Err(NetworkFailure::TimedOut),
        Err(refusal) => Err(NetworkFailure::Refused(refusal)),
    }
}
