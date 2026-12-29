//! Removals waiting on a read of their worktree before they ask, so a late read opens no dialog
//! over a newer one; see docs/design/worktrees/removing.md.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AsyncApp, FutureExt, Global};
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use multishell_daemon::worktrees::RemovalFacts;
use tokio::sync::{Mutex, oneshot};

/// `git status` has no timeout, and on a dead mount the dialog never came up.
const FACTS_WAIT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct RemovalRequests {
    reading: HashSet<WorktreeRowId>,
    /// The only one whose read may open a dialog.
    last_asked: Option<WorktreeRowId>,
    /// Held by each worktree's read until git answers, past the wait for it.
    git_turns: HashMap<WorktreeId, Arc<Mutex<()>>>,
}

impl Global for RemovalRequests {}

impl RemovalRequests {
    fn begin(&mut self, row: &WorktreeRowId) -> bool {
        self.last_asked = Some(row.clone());
        self.reading.insert(row.clone())
    }

    fn end(&mut self, row: &WorktreeRowId) -> bool {
        self.reading.remove(row);
        let was_last_asked = self.last_asked.as_ref() == Some(row);
        if was_last_asked {
            self.last_asked = None;
        }
        was_last_asked
    }
}

/// `false` where an earlier click's read still runs, which then answers for this one.
pub(super) fn begin_read(row: &WorktreeRowId, cx: &mut App) -> bool {
    cx.default_global::<RemovalRequests>().begin(row)
}

#[cfg(test)]
pub(super) fn is_reading_for_test(row: &WorktreeRowId, cx: &App) -> bool {
    cx.global::<RemovalRequests>().reading.contains(row)
}

/// Whether it is still the last row asked about.
pub(super) fn end_read(row: &WorktreeRowId, cx: &mut App) -> bool {
    cx.default_global::<RemovalRequests>().end(row)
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
    let waited = reading.with_timeout(FACTS_WAIT, cx.background_executor());
    waited.await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::TestAppContext;
    use multishell_core::model::project::ProjectId;
    use tokio::sync::Semaphore;

    use super::*;

    fn row(worktree: &str) -> WorktreeRowId {
        WorktreeRowId {
            project: ProjectId::new("/repo"),
            worktree: WorktreeId::new(worktree),
        }
    }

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
        let (first, last) = (row("/first"), row("/last"));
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
        let (again, other) = (row("/again"), row("/other"));
        let mut requests = RemovalRequests::default();
        requests.begin(&again);
        requests.begin(&other);

        assert!(!requests.begin(&again));

        assert!(!requests.end(&other));
        assert!(requests.end(&again));
        assert!(requests.begin(&again));
    }
}
