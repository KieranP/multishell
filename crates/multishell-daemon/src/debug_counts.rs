//! What the daemon counts for the app's debug tools, and its sessions as they
//! stand when asked. See docs/design/debug-tools.md.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::protocol::SessionId;
use crate::sessions::Sessions;
use crate::work_recording::RecordedWork;

/// Counted whether or not the tools are on, an add a batch, since the daemon
/// is not told when they are.
#[derive(Default)]
pub(crate) struct DebugCounters {
    file_events: AtomicU64,
}

impl DebugCounters {
    pub(crate) fn note_file_events(&self, count: usize) {
        self.file_events.fetch_add(count as u64, Ordering::Relaxed);
    }

    /// `work` is taken as the request is read, so one sent after it finds none of it.
    pub(crate) async fn read(&self, sessions: &Sessions, work: RecordedWork) -> DebugCounts {
        DebugCounts {
            sessions: sessions.usages().await,
            file_events: self.file_events.load(Ordering::Relaxed),
            work,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugCounts {
    pub sessions: Vec<SessionUsage>,
    /// The folders the file watcher has reported changed since the daemon started.
    pub file_events: u64,
    /// Since the last read; the first starts the recording, so it has none.
    pub work: RecordedWork,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionUsage {
    pub session: SessionId,
    /// The program in its pty, `None` once that has ended.
    pub pid: Option<i32>,
    /// What the daemon's copy of the screen and its scrollback holds; `None`
    /// where the session was too busy to say.
    pub terminal_memory: Option<u64>,
}
