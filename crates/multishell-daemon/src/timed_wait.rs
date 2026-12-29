//! A wait for a time that may not be set, for a `select!` loop.

use std::pin::Pin;

use tokio::time::{Instant, Sleep};

/// Never returns where there is no deadline, so its arm needs no guard.
pub async fn sleep_until(deadline: Option<impl Into<Instant>>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

/// One timer kept over a loop's turns, for a loop that turns often: each timer made anew wakes the
/// thread again to be waited on.
#[derive(Default)]
pub(crate) struct KeptTimer(Option<Pin<Box<Sleep>>>);

impl KeptTimer {
    pub(crate) async fn sleep_until(&mut self, deadline: Option<impl Into<Instant>>) {
        let Some(deadline) = deadline.map(Into::into) else {
            return std::future::pending().await;
        };
        let timer = self
            .0
            .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(deadline)));
        if timer.deadline() != deadline {
            timer.as_mut().reset(deadline);
        }
        timer.as_mut().await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_passed_deadline_returns_and_none_never_does() {
        sleep_until(Some(Instant::now())).await;

        let bound = Duration::from_millis(20);
        let waited = tokio::time::timeout(bound, sleep_until(None::<Instant>)).await;
        assert!(waited.is_err());
    }

    #[tokio::test]
    async fn a_kept_timer_waits_for_the_deadline_it_was_last_given() {
        let start = Instant::now();
        let at = |milliseconds| Some(start + Duration::from_millis(milliseconds));
        let bound = Duration::from_millis(5);
        let mut timer = KeptTimer::default();
        let given_up = tokio::time::timeout(bound, timer.sleep_until(at(60_000))).await;
        assert!(given_up.is_err());

        for milliseconds in [20, 20, 40] {
            timer.sleep_until(at(milliseconds)).await;
            let elapsed = start.elapsed().as_millis();
            assert!(
                (milliseconds.into()..60_000).contains(&elapsed),
                "{elapsed}"
            );
        }

        let waited = tokio::time::timeout(bound, timer.sleep_until(None::<Instant>)).await;
        assert!(waited.is_err());
    }
}
