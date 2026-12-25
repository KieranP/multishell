//! A git run that waits on a network, so it takes no password and is given up
//! on: a fetch, a push, or a look at what a remote has.

use std::io;
use std::path::Path;
use std::time::Duration;

use multishell_subprocess::bounded_run::{BoundedEnd, run_bounded};

use super::GitRefusal;
use super::git_run::GitRun;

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
) -> io::Result<BoundedEnd> {
    let mut run = GitRun::of(arguments);
    run.set_variable("GIT_TERMINAL_PROMPT", "0");
    run_bounded(&run.launch(git, folder), bound, None).await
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
        Err(error) => Err(NetworkFailure::Refused(GitRefusal::unstarted(&error))),
    }
}
