//! A program awaited and stopped by whoever started it: to its end, a time bound or a stop.

use std::io;
use std::pin::Pin;
use std::time::Duration;

use tokio::sync::oneshot;

use crate::process_group::{KILL_AFTER_HANG_UP, hang_up_group, is_pid_in_use, kill_group};
use crate::program_exit::{Child, ProgramExit, wait_for_exit};

/// A started program with the wait for its exit, so that a stop signals the group it awaits.
pub struct RunningProgram {
    pid: i32,
    exit: Pin<Box<dyn Future<Output = io::Result<ProgramExit>> + Send>>,
}

/// What brought a run to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnding {
    ByItself,
    TimedOut { after: Duration },
    Stopped,
}

impl RunningProgram {
    pub fn new(child: Child) -> RunningProgram {
        RunningProgram {
            pid: child.pid,
            exit: Box::pin(wait_for_exit(child)),
        }
    }

    /// Its end, for a caller that reads its output meanwhile. Once answered, nothing is left to
    /// await or stop.
    pub async fn exited(&mut self) -> io::Result<ProgramExit> {
        (&mut self.exit).await
    }

    /// Hangs up on the program's group, then kills it after the grace even where
    /// the program itself ended sooner. docs/design/hooks.md says why.
    pub async fn stop(mut self) -> io::Result<ProgramExit> {
        hang_up_group(self.pid);
        let hung_up_at = tokio::time::Instant::now();
        if let Ok(exit) = tokio::time::timeout(KILL_AFTER_HANG_UP, &mut self.exit).await {
            tokio::spawn(async move {
                tokio::time::sleep_until(hung_up_at + KILL_AFTER_HANG_UP).await;
                // A child trapping the hang-up outlives the leader. A live pid now is
                // a stranger's, since the leader is reaped, so its group is left be.
                if !is_pid_in_use(self.pid) {
                    kill_group(self.pid);
                }
            });
            return exit;
        }
        kill_group(self.pid);
        self.exit.await
    }

    /// Runs to its end, `bound` or `stopped`, whichever comes first.
    pub async fn end_or_stop(
        mut self,
        bound: Option<Duration>,
        stopped: impl Future<Output = ()>,
    ) -> io::Result<(ProgramExit, RunEnding)> {
        let bound_passed = async {
            match bound {
                Some(bound) => {
                    tokio::time::sleep(bound).await;
                    bound
                }
                None => std::future::pending().await,
            }
        };
        let ending = tokio::select! {
            exit = &mut self.exit => return Ok((exit?, RunEnding::ByItself)),
            after = bound_passed => RunEnding::TimedOut { after },
            () = stopped => RunEnding::Stopped,
        };
        Ok(match (self.stop().await?, ending) {
            // A hang-up's death is never 0, so it was already on its way out: see
            // docs/design/architecture.md.
            (exit @ ProgramExit::Code(0), RunEnding::TimedOut { .. }) => {
                (exit, RunEnding::ByItself)
            }
            ended => ended,
        })
    }
}

/// Waits for something to be sent on `stop`, for ever where its sender was
/// dropped without sending.
pub async fn stop_sent(stop: &mut oneshot::Receiver<()>) {
    // A receiver that has answered once panics on being awaited again.
    if stop.is_terminated() || stop.await.is_err() {
        std::future::pending::<()>().await;
    }
}
