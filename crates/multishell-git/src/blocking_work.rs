//! Reads of the disk off the runtime's own threads, which a mount that has gone would hold.

use super::GitRefusal;

/// Work a stopping runtime lost is git unanswered.
pub(crate) async fn on_blocking_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, GitRefusal> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| GitRefusal::Unanswered(error.to_string()))
}
