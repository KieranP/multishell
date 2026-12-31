//! A started program and how it ended, awaited without a thread.

use std::fmt;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

use process_wrap::tokio::ChildWrapper;
use rustix::process::{WaitId, WaitIdOptions, waitid};
use serde::{Deserialize, Serialize};
use tokio::signal::unix::{SignalKind, signal};

use crate::exit_usage::ExitWatch;
use crate::process_group::process_id;
use crate::run_recording::RunUnderWay;

/// A started program, reaped once `wait_for_exit` has its exit. Dropped
/// unawaited, tokio reaps it when it ends.
pub struct Child {
    pub pid: i32,
    pub(crate) handle: Box<dyn ChildWrapper>,
    /// Its run as the debug tools record it, which ends as this is dropped.
    pub(crate) run: Option<RunUnderWay>,
}

impl Child {
    pub(crate) fn new(handle: Box<dyn ChildWrapper>) -> io::Result<Child> {
        let pid = handle
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .ok_or_else(|| io::Error::other("the program was reaped as it started"))?;
        Ok(Child {
            pid,
            handle,
            run: None,
        })
    }
}

/// How a program ended, on the wire too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramExit {
    Code(i32),
    Signal(i32),
}

/// As said after "ended with".
impl fmt::Display for ProgramExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProgramExit::Code(code) => write!(f, "status {code}"),
            ProgramExit::Signal(signal) => write!(f, "signal {signal}"),
        }
    }
}

impl From<ExitStatus> for ProgramExit {
    fn from(status: ExitStatus) -> ProgramExit {
        match (status.signal(), status.code()) {
            (Some(signal), _) => ProgramExit::Signal(signal),
            (None, Some(code)) => ProgramExit::Code(code),
            (None, None) => ProgramExit::Code(-1),
        }
    }
}

/// Resolves once the program has exited, with how it ended, reaping it.
pub async fn wait_for_exit(mut child: Child) -> io::Result<ProgramExit> {
    if let Some(run) = &mut child.run {
        let mut watch = ExitWatch::new(child.pid);
        if let Ok(()) = until_exited_unreaped(child.pid, &mut watch).await {
            run.exit_usage = watch.usage();
        }
    }
    Ok(child.handle.wait().await?.into())
}

/// The kernel forgets what a program used once it is reaped, which tokio does
/// as it answers a wait. Most runs end between two looks at the process table.
async fn until_exited_unreaped(pid: i32, watch: &mut ExitWatch) -> io::Result<()> {
    let pid = process_id(pid).ok_or(io::ErrorKind::InvalidInput)?;
    let looking = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    // Listened for before the first look, or an exit between the two is missed.
    let mut child_exits = signal(SignalKind::child())?;
    while waitid(WaitId::Pid(pid), looking)?.is_none() {
        tokio::select! {
            _ = child_exits.recv() => {}
            () = watch.look_while_it_runs() => {}
        }
    }
    Ok(())
}
