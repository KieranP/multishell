//! Work off the runtime's own threads.

use tokio::task::spawn_blocking;

use super::readings::ServiceReadFailure;

pub(super) async fn on_blocking_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ServiceReadFailure> {
    spawn_blocking(work)
        .await
        .map_err(|_| ServiceReadFailure::NotRun)
}
