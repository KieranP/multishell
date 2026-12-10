use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A session on one daemon, never reused while that daemon runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub(crate) u64);

/// Pairs a reply with its request, unique per connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct RequestId(pub(crate) u64);

/// A grid's cells and their size in pixels, which programs read in size
/// reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u32,
    pub cell_height: u32,
}

/// A program and its arguments, run in place of the login shell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchCommand {
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

/// What a new session starts with. The environment is laid over the daemon's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLaunch {
    /// `None` runs `shell` with its integration.
    pub command: Option<LaunchCommand>,
    /// `None` is the daemon user's login shell.
    pub shell: Option<PathBuf>,
    pub directory: PathBuf,
    pub size: TerminalSize,
    pub environment: Vec<(String, String)>,
}

/// What a session's dot says. No state is the absence of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// A command is working. About the process, so it stays while the pane
    /// is looked at.
    Running,
    /// Finished since the pane was last looked at; looking clears it.
    Done,
    /// Finished badly; it survives being looked at, a glance not being acting.
    Failed,
}

/// What a session's shell and terminal last said of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The title the program last set; `None` where it set none or cleared it.
    pub title: Option<String>,
    /// The directory the shell last reported.
    pub directory: Option<PathBuf>,
    pub state: Option<SessionState>,
}

/// How a session's program ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionExit {
    Code(i32),
    Signal(i32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RequestBody {
    OpenSession(SessionLaunch),
    /// Answered with the session's size, then a snapshot frame, then its
    /// output as it comes.
    Attach {
        session: SessionId,
    },
    Detach {
        session: SessionId,
    },
    Resize {
        session: SessionId,
        size: TerminalSize,
    },
    CloseSession {
        session: SessionId,
    },
    /// Whether this client shows the session in the pane with the keyboard of
    /// a window being looked at.
    SetSeen {
        session: SessionId,
        is_seen: bool,
    },
    /// The user's own clear of the session's state.
    ClearState {
        session: SessionId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RequestMessage {
    pub(crate) id: RequestId,
    pub(crate) body: RequestBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyBody {
    SessionOpened { session: SessionId },
    Attached { size: TerminalSize },
    Done,
}

/// Why a daemon could not do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum RequestFailure {
    #[error("no session {0:?} runs on this host")]
    NoSuchSession(SessionId),
    #[error("the session could not start: {0}")]
    LaunchFailed(String),
    #[error("the daemon is shutting down")]
    ShuttingDown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReplyMessage {
    pub(crate) id: RequestId,
    pub(crate) result: Result<ReplyBody, RequestFailure>,
}

/// Something a daemon tells the clients attached to what it concerns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The last of its output has been sent before this.
    SessionExited {
        session: SessionId,
        exit: SessionExit,
    },
    /// Sent after the snapshot on attach, then on each change.
    SessionChanged {
        session: SessionId,
        summary: SessionSummary,
    },
}
