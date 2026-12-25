//! Writes to one file in order and one at a time, whichever thread runs each;
//! see docs/design/state-and-store.md.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A place in the order, taken where the value to write is read. A write
/// whose ticket is older than the last landed is dropped, not written.
#[derive(Debug)]
pub struct SaveTicket(u64);

/// The counters sit apart from `writing`, which a write holds throughout: tickets are issued
/// on the UI thread, and a stalled volume would hold the window.
#[derive(Debug, Default)]
pub(crate) struct SaveOrder {
    issued: AtomicU64,
    landed: AtomicU64,
    writing: Mutex<()>,
}

impl SaveOrder {
    pub(crate) fn issue(&self) -> SaveTicket {
        SaveTicket(self.issued.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// A ticket was issued that no write has landed, a failed one included.
    pub(crate) fn has_unlanded_ticket(&self) -> bool {
        self.issued.load(Ordering::Relaxed) > self.landed.load(Ordering::Acquire)
    }

    /// What `write` returned, or `None` where a later ticket landed first.
    pub(crate) fn land<T, E>(
        &self,
        ticket: &SaveTicket,
        write: impl FnOnce() -> Result<T, E>,
    ) -> Result<Option<T>, E> {
        // A write that panicked left nothing half-counted, so the lock is still good.
        let _writing = self
            .writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if ticket.0 <= self.landed.load(Ordering::Acquire) {
            return Ok(None);
        }
        let value = write()?;
        self.landed.store(ticket.0, Ordering::Release);
        Ok(Some(value))
    }
}

#[cfg(test)]
pub(crate) mod held_write {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::SaveOrder;

    /// A write that stays inside `land` until dropped, on a thread of its own.
    pub(crate) struct HeldWrite {
        release: Option<mpsc::Sender<()>>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl HeldWrite {
        pub(crate) fn new(order: &Arc<SaveOrder>) -> HeldWrite {
            let ticket = order.issue();
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel::<()>();
            let order = Arc::clone(order);
            let thread = thread::spawn(move || {
                let _ = order.land(&ticket, || {
                    entered_tx.send(()).unwrap();
                    let _ = release_rx.recv();
                    Ok::<_, ()>(())
                });
            });
            entered_rx.recv().unwrap();
            HeldWrite {
                release: Some(release_tx),
                thread: Some(thread),
            }
        }

        /// Whether `call` returns while the write is held. Held, the write
        /// never ends, so the bound only tells a wait from none.
        pub(crate) fn answers(&self, call: impl FnOnce() + Send + 'static) -> bool {
            let (returned_tx, returned_rx) = mpsc::channel();
            thread::spawn(move || {
                call();
                let _ = returned_tx.send(());
            });
            returned_rx.recv_timeout(Duration::from_secs(10)).is_ok()
        }
    }

    impl Drop for HeldWrite {
        fn drop(&mut self) {
            drop(self.release.take());
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::held_write::HeldWrite;
    use super::*;

    #[test]
    fn a_ticket_is_issued_while_a_write_is_still_landing() {
        let order = Arc::new(SaveOrder::default());
        let held = HeldWrite::new(&order);
        let asking = Arc::clone(&order);

        assert!(held.answers(move || {
            asking.issue();
        }));
    }

    #[test]
    fn a_write_still_landing_is_answered_as_unlanded_without_waiting_for_it() {
        let order = Arc::new(SaveOrder::default());
        let held = HeldWrite::new(&order);
        let asking = Arc::clone(&order);

        assert!(held.answers(move || assert!(asking.has_unlanded_ticket())));
    }

    #[test]
    fn a_ticket_whose_write_failed_is_unlanded_until_it_is_written_again() {
        let order = SaveOrder::default();
        let ticket = order.issue();

        let failed = order.land(&ticket, || Err::<(), _>("no permission"));

        assert_eq!(failed, Err("no permission"));
        assert!(order.has_unlanded_ticket());
        assert_eq!(order.land(&ticket, || Ok::<_, ()>(1)), Ok(Some(1)));
        assert!(!order.has_unlanded_ticket());
    }

    #[test]
    fn a_ticket_older_than_the_last_landed_writes_nothing() {
        let order = SaveOrder::default();
        let first = order.issue();
        let second = order.issue();

        assert_eq!(order.land(&second, || Ok::<_, ()>(2)), Ok(Some(2)));
        assert_eq!(order.land(&first, || Ok::<_, ()>(1)), Ok(None));
        assert!(!order.has_unlanded_ticket());
    }
}
