//! What a session's program writes, gathered on a thread of its own as Ghostty does, so a parse
//! never stops the program: docs/design/terminals/output.md.

use std::io::{self, PipeReader, PipeWriter, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use tokio::sync::mpsc;

/// The threads the local terminals' output is read on. Linux keeps 15 bytes of a name, which
/// leaves this one and the sessions' thread's the same.
pub const SESSION_OUTPUT_THREAD_NAME: &str = "multishell-session-output";

const LARGEST_BATCH: usize = 64 * 1024;
/// With the batch being gathered and the one being parsed, Ghostty's four: it measured fewer
/// as slower and more as no faster.
const BATCHES_WAITING: usize = 2;
/// What macOS holds of a pty's output. This much means the program waits to write more.
const FULL_KERNEL_QUEUE: usize = 1024;
/// A program refills the kernel's queue in microseconds, less than a sleep and a wake take.
const READS_BEFORE_A_SLEEP: usize = 16;
/// A program quiet for this long has written what it had.
const LONGEST_SLEEP: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 1_000_000,
};
/// All the sleeps for one batch, well inside a frame of the screen.
const LONGEST_GATHERING: Duration = Duration::from_millis(3);
/// It reads, polls and sends, with its buffer on the heap.
const STACK_SIZE: usize = 128 * 1024;

/// Dropped, it ends its thread and waits for nothing.
pub(super) struct SessionOutput {
    batches: mpsc::Receiver<Vec<u8>>,
    stop: PipeWriter,
}

impl SessionOutput {
    pub(super) fn start(controller: impl AsFd + Send + 'static) -> io::Result<SessionOutput> {
        let (stopped, stop) = io::pipe()?;
        let (sender, batches) = mpsc::channel(BATCHES_WAITING);
        let gatherer = Gatherer {
            controller,
            stopped,
            batches: sender,
        };
        std::thread::Builder::new()
            .name(SESSION_OUTPUT_THREAD_NAME.to_owned())
            .stack_size(STACK_SIZE)
            .spawn(move || gatherer.run())?;
        Ok(SessionOutput { batches, stop })
    }

    /// `None` once every holder of the pty's other side has closed it.
    pub(super) async fn next(&mut self) -> Option<Vec<u8>> {
        self.batches.recv().await
    }

    /// What the pty holds now still comes, then `None`, though someone keeps its other side.
    pub(super) fn finish(&mut self) {
        // A byte rather than the pipe's closing, as a program started while the pipe opened may
        // hold its other copy.
        let _ended_already = self.stop.write(&[0]);
    }
}

impl Drop for SessionOutput {
    fn drop(&mut self) {
        self.finish();
    }
}

struct Gatherer<Controller> {
    controller: Controller,
    stopped: PipeReader,
    batches: mpsc::Sender<Vec<u8>>,
}

struct Gathered {
    length: usize,
    is_last: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum AfterDryRead {
    Deliver,
    ReadAgain,
    Sleep,
}

#[derive(PartialEq, Eq)]
enum Woken {
    ByOutput,
    ByTimeout,
    ToStop,
}

impl<Controller: AsFd> Gatherer<Controller> {
    fn run(self) {
        let mut buffer = vec![0; LARGEST_BATCH];
        let mut is_finishing = false;
        loop {
            let gathered = self.gather(&mut buffer);
            let batch = &buffer[..gathered.length];
            if !batch.is_empty() && self.batches.blocking_send(batch.to_vec()).is_err() {
                return;
            }
            if gathered.is_last {
                return;
            }
            let may_hold_more = batch.len() == LARGEST_BATCH;
            if may_hold_more {
                continue;
            }
            if is_finishing {
                return;
            }
            is_finishing = self.sleep(None) == Woken::ToStop;
        }
    }

    fn gather(&self, buffer: &mut [u8]) -> Gathered {
        let mut length = 0;
        let mut dry_reads = 0;
        let mut first_sleep: Option<Instant> = None;
        let mut is_last = false;
        while length < buffer.len() && !is_last {
            match rustix::io::read(&self.controller, &mut buffer[length..]) {
                Ok(count) if count > 0 => {
                    length += count;
                    dry_reads = 0;
                }
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => {
                    dry_reads += 1;
                    let slept = first_sleep.map_or(Duration::ZERO, |it| it.elapsed());
                    match after_dry_read(length, dry_reads, slept, self.is_session_behind()) {
                        AfterDryRead::Deliver => break,
                        AfterDryRead::ReadAgain => {}
                        AfterDryRead::Sleep => {
                            first_sleep.get_or_insert_with(Instant::now);
                            match self.sleep(Some(&LONGEST_SLEEP)) {
                                Woken::ByOutput => {}
                                Woken::ByTimeout | Woken::ToStop => break,
                            }
                        }
                    }
                }
                // Every holder of the other side has closed it: macOS reads nothing, Linux EIO.
                Ok(_) | Err(_) => is_last = true,
            }
        }
        Gathered { length, is_last }
    }

    fn is_session_behind(&self) -> bool {
        self.batches.capacity() < self.batches.max_capacity()
    }

    fn sleep(&self, longest: Option<&Timespec>) -> Woken {
        let mut watched = [
            PollFd::new(&self.controller, PollFlags::IN),
            PollFd::new(&self.stopped, PollFlags::IN),
        ];
        match poll(&mut watched, longest) {
            Ok(0) => Woken::ByTimeout,
            Ok(_) if watched[1].revents().is_empty() => Woken::ByOutput,
            Err(Errno::INTR) => Woken::ByOutput,
            Ok(_) | Err(_) => Woken::ToStop,
        }
    }
}

/// Less than the kernel holds is an echo or a redraw, which is never kept back. More is, but
/// only while the session has a batch to parse before it.
fn after_dry_read(
    gathered: usize,
    dry_reads: usize,
    slept: Duration,
    is_session_behind: bool,
) -> AfterDryRead {
    if gathered < FULL_KERNEL_QUEUE {
        AfterDryRead::Deliver
    } else if dry_reads <= READS_BEFORE_A_SLEEP {
        AfterDryRead::ReadAgain
    } else if is_session_behind && slept < LONGEST_GATHERING {
        AfterDryRead::Sleep
    } else {
        AfterDryRead::Deliver
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::os::fd::OwnedFd;
    use std::sync::{Arc, Weak};

    use multishell_core::shared::terminal::TerminalSize;
    use multishell_test_support::wait::poll_until_async;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);

    fn opened() -> (SessionOutput, Weak<OwnedFd>, OwnedFd) {
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let (controller, replica) = crate::pty::open(size).unwrap();
        let controller = Arc::new(controller);
        let held = Arc::downgrade(&controller);
        let output = SessionOutput::start(controller).unwrap();
        let program = replica.as_fd().try_clone_to_owned().unwrap();
        (output, held, program)
    }

    fn letters(length: usize) -> Vec<u8> {
        (b'a'..=b'z').cycle().take(length).collect()
    }

    fn write_all(program: &OwnedFd, mut output: &[u8]) {
        while !output.is_empty() {
            match rustix::io::write(program, output) {
                Ok(count) => output = &output[count..],
                Err(_) => return,
            }
        }
    }

    /// The thread was the last to hold it, so it has ended.
    pub(in crate::sessions) async fn is_let_go(controller: &Weak<OwnedFd>) -> bool {
        poll_until_async(PATIENCE, || controller.upgrade().is_none()).await
    }

    async fn is_held_up(output: &SessionOutput) -> bool {
        tokio::time::timeout(PATIENCE, async {
            while output.batches.len() < BATCHES_WAITING && !output.batches.is_closed() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .is_ok()
    }

    #[test]
    fn less_than_the_kernel_holds_is_delivered_at_once_however_far_behind_the_session_is() {
        for is_session_behind in [false, true] {
            for gathered in [1, FULL_KERNEL_QUEUE - 1] {
                assert_eq!(
                    after_dry_read(gathered, 1, Duration::ZERO, is_session_behind),
                    AfterDryRead::Deliver
                );
            }
        }
    }

    #[test]
    fn a_flood_is_read_again_then_slept_on_only_while_the_session_is_behind() {
        let after = |dry_reads, slept, is_behind| {
            after_dry_read(FULL_KERNEL_QUEUE, dry_reads, slept, is_behind)
        };
        let dry = READS_BEFORE_A_SLEEP + 1;

        assert_eq!(after(1, Duration::ZERO, false), AfterDryRead::ReadAgain);
        assert_eq!(after(dry, Duration::ZERO, false), AfterDryRead::Deliver);
        assert_eq!(after(dry, Duration::ZERO, true), AfterDryRead::Sleep);
        assert_eq!(after(dry, LONGEST_GATHERING, true), AfterDryRead::Deliver);
    }

    #[tokio::test]
    async fn each_key_echoed_comes_by_itself_as_it_is_written() {
        let (mut output, _, program) = opened();

        for key in [b"a", b"b", b"c"] {
            write_all(&program, key);
            let came = tokio::time::timeout(PATIENCE, output.next()).await;
            assert_eq!(came, Ok(Some(key.to_vec())));
        }
    }

    #[tokio::test]
    async fn a_flood_comes_whole_and_in_few_batches_to_a_session_kept_busy() {
        let (mut output, _, program) = opened();
        let flood = letters(1024 * 1024);
        let written = flood.clone();
        let writing = std::thread::spawn(move || write_all(&program, &written));

        let mut came = Vec::new();
        let mut batches = 0;
        loop {
            let _ended = is_held_up(&output).await;
            let batch = tokio::time::timeout(PATIENCE, output.next()).await;
            let Some(batch) = batch.unwrap() else {
                break;
            };
            assert!(batch.len() <= LARGEST_BATCH);
            came.extend(batch);
            batches += 1;
        }

        writing.join().unwrap();
        assert!(came == flood, "{} of {} bytes", came.len(), flood.len());
        let mean = came.len() / batches;
        assert!(mean >= 8 * FULL_KERNEL_QUEUE, "{mean} bytes a batch");
    }

    #[tokio::test]
    async fn letting_go_of_a_quiet_programs_output_ends_its_thread() {
        let (output, controller, _program) = opened();

        drop(output);

        assert!(is_let_go(&controller).await);
    }

    #[tokio::test]
    async fn letting_go_of_a_flood_no_one_takes_ends_its_thread() {
        let (output, controller, program) = opened();
        let writing = std::thread::spawn(move || write_all(&program, &letters(1024 * 1024)));
        assert!(is_held_up(&output).await);

        drop(output);

        assert!(is_let_go(&controller).await);
        writing.join().unwrap();
    }

    #[tokio::test]
    async fn the_last_output_comes_before_the_end_and_the_thread_goes_with_the_program() {
        let (mut output, controller, program) = opened();
        write_all(&program, b"last words");
        drop(program);

        let mut came = Vec::new();
        while let Some(batch) = tokio::time::timeout(PATIENCE, output.next()).await.unwrap() {
            came.extend(batch);
        }

        assert_eq!(came, b"last words");
        assert!(is_let_go(&controller).await);
    }
}
