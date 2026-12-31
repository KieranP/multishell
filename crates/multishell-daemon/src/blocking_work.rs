//! File work off the runtime's own threads: a large copy, or a folder on a mount that has gone,
//! would otherwise hold one, and every request served there.

use std::io;

use multishell_git::GitRefusal;
use tokio::task::JoinError;

use crate::protocol::RequestFailure;

/// The work gave no answer. Only a runtime shutting down loses any, as nothing run here panics.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub(crate) struct WorkLost(#[from] JoinError);

/// Starts as it is called, and goes to its end even where the wait for it is dropped.
pub(crate) fn on_blocking_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, WorkLost>> + Send + 'static {
    let working = tokio::task::spawn_blocking(work);
    async move { Ok(working.await?) }
}

impl From<WorkLost> for RequestFailure {
    fn from(_: WorkLost) -> RequestFailure {
        RequestFailure::ShuttingDown
    }
}

impl From<WorkLost> for io::Error {
    fn from(lost: WorkLost) -> io::Error {
        io::Error::other(lost)
    }
}

impl From<WorkLost> for GitRefusal {
    fn from(lost: WorkLost) -> GitRefusal {
        GitRefusal::Unanswered(lost.to_string())
    }
}
