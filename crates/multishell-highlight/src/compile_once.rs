use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

enum State<T> {
    Empty,
    Compiling,
    Compiled(T),
}

/// A value made once and kept once made: a failed compile leaves it empty for the next caller
/// to try again, and a caller arriving mid-compile waits for it rather than compiling too.
pub(crate) struct CompileOnce<T> {
    state: Mutex<State<T>>,
    finished: Condvar,
    on_wait: Option<Box<dyn Fn() + Send + Sync>>,
}

impl<T: Clone> CompileOnce<T> {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State::Empty),
            finished: Condvar::new(),
            on_wait: None,
        }
    }

    #[cfg(test)]
    fn reporting_waits(on_wait: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            on_wait: Some(Box::new(on_wait)),
            ..Self::new()
        }
    }

    /// The compile runs outside the lock: its 100 ms is too long to hold one, so waiters
    /// wait on the condition instead.
    pub(crate) fn get_or_compile(&self, compile: impl FnOnce() -> Option<T>) -> Option<T> {
        let mut state = self.lock();
        loop {
            match &*state {
                State::Compiled(value) => return Some(value.clone()),
                State::Compiling => {
                    if let Some(on_wait) = &self.on_wait {
                        on_wait();
                    }
                    state = self
                        .finished
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                State::Empty => break,
            }
        }
        *state = State::Compiling;
        drop(state);
        let mut finishing = Finishing {
            once: self,
            compiled: None,
        };
        finishing.compiled = compile();
        finishing.compiled.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Settles the state as it drops, so a compile that panics leaves it empty rather than
/// waiters waiting for ever.
struct Finishing<'once, T: Clone> {
    once: &'once CompileOnce<T>,
    compiled: Option<T>,
}

impl<T: Clone> Drop for Finishing<'_, T> {
    fn drop(&mut self) {
        *self.once.lock() = match self.compiled.take() {
            Some(value) => State::Compiled(value),
            None => State::Empty,
        };
        self.once.finished.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use super::CompileOnce;

    struct SecondCaller {
        compiles: Arc<AtomicUsize>,
        finished: JoinHandle<Option<u32>>,
    }

    fn start_second_caller(
        once: &Arc<CompileOnce<u32>>,
        waits_or_compiles: &Receiver<()>,
        signal: Sender<()>,
    ) -> SecondCaller {
        let compiles = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&compiles);
        let shared = Arc::clone(once);
        let finished = thread::spawn(move || {
            shared.get_or_compile(|| {
                counted.fetch_add(1, Ordering::SeqCst);
                signal.send(()).expect("the test waits for this signal");
                Some(2)
            })
        });
        waits_or_compiles
            .recv_timeout(Duration::from_secs(10))
            .expect("the second caller waits or compiles");
        SecondCaller { compiles, finished }
    }

    fn slot() -> (Arc<CompileOnce<u32>>, Receiver<()>, Sender<()>) {
        let (signal, waits_or_compiles) = channel();
        let on_wait = signal.clone();
        let once = Arc::new(CompileOnce::reporting_waits(move || {
            on_wait.send(()).expect("the test waits for this signal");
        }));
        (once, waits_or_compiles, signal)
    }

    #[test]
    fn a_caller_arriving_mid_compile_waits_for_it_rather_than_compiling_again() {
        let (once, waits_or_compiles, signal) = slot();
        let mut second = None;

        let first = once.get_or_compile(|| {
            second = Some(start_second_caller(&once, &waits_or_compiles, signal));
            Some(1)
        });
        let second = second.expect("the first compile ran");

        assert_eq!(first, Some(1));
        assert_eq!(second.finished.join().expect("no caller panics"), Some(1));
        assert_eq!(second.compiles.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_caller_waiting_on_a_compile_that_fails_compiles_it_itself() {
        let (once, waits_or_compiles, signal) = slot();
        let mut second = None;

        let first = once.get_or_compile(|| {
            second = Some(start_second_caller(&once, &waits_or_compiles, signal));
            None
        });
        let second = second.expect("the first compile ran");

        assert_eq!(first, None);
        assert_eq!(second.finished.join().expect("no caller panics"), Some(2));
        assert_eq!(second.compiles.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_compile_that_panics_leaves_the_value_to_compile_again() {
        let once = CompileOnce::new();

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            once.get_or_compile(|| -> Option<u32> { panic!("the compile fails") })
        }));

        assert!(panicked.is_err());
        assert_eq!(once.get_or_compile(|| Some(3)), Some(3));
    }
}
