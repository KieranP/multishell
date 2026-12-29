//! What a Cancel can end, by the id the app gave each.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct RunningOperations(Arc<Mutex<HashMap<Uuid, Stop>>>);

/// Tells one operation to stop, once for one that waits and for good for one that looks.
struct Stop {
    sender: oneshot::Sender<()>,
    is_stopped: Arc<AtomicBool>,
}

/// Keeps an operation where a Cancel finds it, until dropped.
#[must_use = "an operation let go of cannot be stopped"]
pub(crate) struct RunningOperation {
    id: Uuid,
    operations: RunningOperations,
    is_stopped: Arc<AtomicBool>,
}

impl RunningOperations {
    /// The receiver hears a stop; `RunningOperation::is_stopped` says whether one came.
    pub(crate) fn start(&self, id: Uuid) -> (RunningOperation, oneshot::Receiver<()>) {
        let (sender, stopped) = oneshot::channel();
        let is_stopped = Arc::new(AtomicBool::new(false));
        let running = RunningOperation {
            id,
            operations: self.clone(),
            is_stopped: is_stopped.clone(),
        };
        self.stops().insert(id, Stop { sender, is_stopped });
        (running, stopped)
    }

    /// Nothing for one that has already ended.
    pub(crate) fn stop(&self, id: Uuid) {
        if let Some(stop) = self.stops().remove(&id) {
            stop.is_stopped.store(true, Ordering::Relaxed);
            let _ended_meanwhile = stop.sender.send(());
        }
    }

    fn stops(&self) -> MutexGuard<'_, HashMap<Uuid, Stop>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RunningOperation {
    pub(crate) fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::Relaxed)
    }
}

impl Drop for RunningOperation {
    fn drop(&mut self) {
        self.operations.stops().remove(&self.id);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn never_stopped() -> oneshot::Receiver<()> {
        let (stop, stopped) = oneshot::channel();
        std::mem::forget(stop);
        stopped
    }

    #[test]
    fn a_stop_reaches_the_operation_it_names_by_both_ways_of_asking() {
        let operations = RunningOperations::default();
        let (named, other) = (Uuid::new_v4(), Uuid::new_v4());
        let (running, mut stopped) = operations.start(named);
        let (untouched, mut still_waiting) = operations.start(other);

        operations.stop(named);

        assert!(running.is_stopped());
        assert_eq!(stopped.try_recv(), Ok(()));
        assert!(!untouched.is_stopped());
        assert!(still_waiting.try_recv().is_err());
    }

    #[test]
    fn an_operation_let_go_of_leaves_nothing_to_stop() {
        let operations = RunningOperations::default();
        let (running, _stopped) = operations.start(Uuid::new_v4());

        drop(running);

        assert!(operations.stops().is_empty());
    }
}
