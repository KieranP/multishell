//! A git run that waits on a network, so it takes no password and is given up
//! on: a fetch, a push, or a look at what a remote has.

use std::io;
use std::path::Path;
use std::time::Duration;

use super::executable::login_variables;
use super::{GitRefusal, git_arguments_and_removals, git_environment, git_launch};
use crate::bounded_run::{BoundedEnd, run_bounded};
use crate::protocol::RequestFailure;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NetworkFailure {
    Refused(GitRefusal),
    TimedOut,
}

impl From<NetworkFailure> for RequestFailure {
    fn from(failure: NetworkFailure) -> RequestFailure {
        match failure {
            NetworkFailure::Refused(refusal) => RequestFailure::Git(refusal.0),
            NetworkFailure::TimedOut => RequestFailure::RemoteTimedOut,
        }
    }
}

pub(super) async fn run_on_network(
    bound: Duration,
    git: &Path,
    directory: &Path,
    asked: &[&str],
) -> io::Result<BoundedEnd> {
    let (arguments, removed) = git_arguments_and_removals(asked);
    let removed: Vec<&str> = removed.iter().map(String::as_str).collect();
    let mut environment = git_environment(&login_variables());
    environment.push(("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()));
    let launch = git_launch(git, directory, &arguments, &environment, &removed);
    run_bounded(&launch, bound, None).await
}

/// `run_on_network` where only its success matters.
pub(super) async fn succeed_on_network(
    bound: Duration,
    git: &Path,
    directory: &Path,
    asked: &[&str],
) -> Result<(), NetworkFailure> {
    match run_on_network(bound, git, directory, asked).await {
        Ok(BoundedEnd::Exited(output)) if output.succeeded() => Ok(()),
        Ok(BoundedEnd::Exited(output)) => {
            Err(NetworkFailure::Refused(GitRefusal::of(&output, asked)))
        }
        Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) => Err(NetworkFailure::TimedOut),
        Err(error) => Err(NetworkFailure::Refused(GitRefusal::unstarted(&error))),
    }
}
