//! Removals waiting on a read of their worktree before they ask, so a late read opens no dialog
//! over a newer one; see docs/design/worktrees/removing.md.

use std::collections::{HashMap, HashSet};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use gpui::{App, AsyncApp, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::worktrees::RemovalFacts;
use tokio::sync::{Mutex, oneshot};

/// `git status` has no timeout, and on a dead mount the dialog never came up.
const FACTS_WAIT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct RemovalRequests {
    reading: HashSet<WorktreeId>,
    /// The only one whose read may open a dialog.
    last_asked: Option<WorktreeId>,
    /// Held by each worktree's read until git answers, past the wait for it.
    git_turns: HashMap<WorktreeId, Arc<Mutex<()>>>,
}

impl Global for RemovalRequests {}

impl RemovalRequests {
    fn begin(&mut self, worktree: &WorktreeId) -> bool {
        self.last_asked = Some(worktree.clone());
        self.reading.insert(worktree.clone())
    }

    fn end(&mut self, worktree: &WorktreeId) -> bool {
        self.reading.remove(worktree);
        let was_last_asked = self.last_asked.as_ref() == Some(worktree);
        if was_last_asked {
            self.last_asked = None;
        }
        was_last_asked
    }
}

/// `false` where an earlier click's read still runs, which then answers for this one.
pub(super) fn begin_read(worktree: &WorktreeId, cx: &mut App) -> bool {
    cx.default_global::<RemovalRequests>().begin(worktree)
}

#[cfg(test)]
pub(super) fn is_reading_for_test(worktree: &WorktreeId, cx: &App) -> bool {
    cx.global::<RemovalRequests>().reading.contains(worktree)
}

/// Whether it is still the last worktree asked about.
pub(super) fn end_read(worktree: &WorktreeId, cx: &mut App) -> bool {
    cx.default_global::<RemovalRequests>().end(worktree)
}

/// `None` where they did not land in time. The read goes on to its end, and the next one there
/// waits for that rather than start another git on a mount that hangs.
pub(super) async fn facts_in_time(
    worktree: &WorktreeId,
    read: impl Future<Output = Option<RemovalFacts>> + Send + 'static,
    cx: &AsyncApp,
) -> Option<RemovalFacts> {
    let git_turn = cx.update(|cx| {
        let requests = cx.default_global::<RemovalRequests>();
        requests
            .git_turns
            .entry(worktree.clone())
            .or_default()
            .clone()
    });
    let reading = async {
        let held = git_turn.lock_owned().await;
        let (landed, facts) = oneshot::channel();
        let running = cx.background_executor().spawn(async move {
            let _stopped_waiting = landed.send(read.await);
            drop(held);
        });
        running.detach();
        facts.await.ok().flatten()
    };
    within(FACTS_WAIT, reading, cx).await.flatten()
}

/// `None` where `future` takes longer than `limit`.
async fn within<T>(limit: Duration, future: impl Future<Output = T>, cx: &AsyncApp) -> Option<T> {
    let mut timer = pin!(cx.background_executor().timer(limit));
    let mut future = pin!(future);
    poll_fn(|context| {
        if let Poll::Ready(value) = future.as_mut().poll(context) {
            return Poll::Ready(Some(value));
        }
        timer.as_mut().poll(context).map(|_| None)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::TestAppContext;
    use tokio::sync::Semaphore;

    use super::*;

    #[test]
    fn a_read_that_outlasts_its_wait_is_waited_out_before_the_same_worktree_is_read_again() {
        let cx = TestAppContext::single();
        let (started, may_end) = (Arc::new(AtomicUsize::new(0)), Arc::new(Semaphore::new(0)));
        let answers = Rc::new(RefCell::new(Vec::new()));
        let ask = || {
            let (started, may_end) = (started.clone(), may_end.clone());
            let read = async move {
                started.fetch_add(1, Ordering::SeqCst);
                let _ended = may_end.acquire().await;
                Some(RemovalFacts::default())
            };
            let answers = answers.clone();
            cx.spawn(async move |cx| {
                let facts = facts_in_time(&WorktreeId::new("/feat"), read, &cx).await;
                answers.borrow_mut().push(facts.is_some());
            })
            .detach();
            cx.run_until_parked();
        };
        let wait_out = || {
            cx.executor().advance_clock(FACTS_WAIT);
            cx.run_until_parked();
        };

        ask();
        wait_out();
        ask();
        wait_out();
        assert_eq!(*answers.borrow(), [false, false]);
        assert_eq!(started.load(Ordering::SeqCst), 1);

        may_end.add_permits(1);
        cx.run_until_parked();
        ask();
        assert_eq!(*answers.borrow(), [false, false, true]);
        assert_eq!(started.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn whichever_read_ends_first_only_the_last_worktree_asked_about_may_ask() {
        let (first, last) = (WorktreeId::new("/first"), WorktreeId::new("/last"));
        for order in [[&first, &last], [&last, &first]] {
            let mut requests = RemovalRequests::default();
            assert!(requests.begin(&first) && requests.begin(&last));
            for worktree in order {
                assert_eq!(requests.end(worktree), *worktree == last);
            }
        }
    }

    #[test]
    fn a_worktree_asked_about_again_during_its_read_starts_none_and_is_the_last_asked() {
        let (again, other) = (WorktreeId::new("/again"), WorktreeId::new("/other"));
        let mut requests = RemovalRequests::default();
        requests.begin(&again);
        requests.begin(&other);

        assert!(!requests.begin(&again));

        assert!(!requests.end(&other));
        assert!(requests.end(&again));
        assert!(requests.begin(&again));
    }
}
