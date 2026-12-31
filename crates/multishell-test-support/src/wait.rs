use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Polls `condition` until it holds or `within` passes, and says which. The
/// bound is a ceiling for a loaded runner, never the evidence itself.
pub fn poll_until(within: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + within;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// `poll_until` for an async test, whose thread the code under test needs
/// meanwhile.
pub async fn poll_until_async(within: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let polling = async {
        while !condition() {
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    };
    tokio::time::timeout(within, polling).await.is_ok()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[tokio::test]
    async fn an_async_wait_ends_as_its_condition_holds_with_the_tests_own_tasks_run_meanwhile() {
        let is_done = Cell::new(false);

        let (held, ()) = tokio::join!(
            poll_until_async(Duration::from_secs(10), || is_done.get()),
            async { is_done.set(true) }
        );

        assert!(held);
    }

    #[tokio::test]
    async fn an_async_wait_for_what_never_comes_ends_at_its_limit() {
        assert!(!poll_until_async(Duration::from_millis(50), || false).await);
    }
}
