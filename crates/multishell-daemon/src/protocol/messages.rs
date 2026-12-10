use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::control::{ControlReply, ControlRequest, wire_uuid};
use crate::git::{FolderKind, ListedWorktree, WorktreeStatus};
use crate::git_watch::{GitStateEvent, GitWatchOrder};
use crate::worktrees::{
    BranchOutcome, BranchRemoval, HookFailure, HookRun, RemovalFacts, WorktreeAddition,
    WorktreeRemoval,
};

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
    #[serde(with = "crate::protocol::wire_path")]
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

/// What a new session starts with. The environment is laid over the daemon's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLaunch {
    /// The app's pane, which the session's hooks name in their reports as
    /// `MULTISHELL_PANE_ID`.
    #[serde(with = "wire_uuid")]
    pub pane: Uuid,
    /// `None` runs `shell` with its integration.
    pub command: Option<LaunchCommand>,
    /// Run through `shell` for its PATH, `shell` taking over with its
    /// integration when it quits; `command` is run instead where both are set.
    #[serde(default)]
    pub tab_command: Option<Vec<String>>,
    /// `None` is the daemon user's login shell.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub shell: Option<PathBuf>,
    #[serde(with = "crate::protocol::wire_path")]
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
    /// Waiting for the user. About the process too, so only its source clears it.
    Waiting,
    /// Finished since the pane was last looked at; looking clears it.
    Done,
    /// Finished badly; it survives being looked at, a glance not being acting.
    Failed,
}

impl SessionState {
    /// A worktree with several sessions shows this one: a failure above a
    /// question, since a question answered still leaves the failure.
    pub fn most_urgent(states: impl IntoIterator<Item = SessionState>) -> Option<SessionState> {
        states.into_iter().max_by_key(|state| match state {
            SessionState::Done => 0,
            SessionState::Running => 1,
            SessionState::Waiting => 2,
            SessionState::Failed => 3,
        })
    }
}

/// What a session's shell and terminal last said of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The title the program last set; `None` where it set none or cleared it.
    pub title: Option<String>,
    /// The directory the shell last reported.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub directory: Option<PathBuf>,
    pub state: Option<SessionState>,
}

/// How a session's program ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionExit {
    Code(i32),
    Signal(i32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// This client answers the helper's requests only a window can, as
    /// `WindowRequest` events.
    AnswerWindowRequests,
    WindowReply {
        ask: WindowAsk,
        reply: ControlReply,
    },
    /// Stops serving the helper's socket, hangs up every session and removes
    /// the integration's files; answered once they are gone.
    ShutDown,
    /// Answered off the connection's reading, as git may take its time.
    FolderKind {
        #[serde(with = "crate::protocol::wire_path")]
        directory: PathBuf,
    },
    ListWorktrees {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
    },
    /// `operation` names the add for a `StopOperation`.
    AddWorktree {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        addition: WorktreeAddition,
    },
    /// The local branch a new `branch` would clash with, before a hook runs.
    BlockingBranch {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        branch: String,
    },
    RemovalFacts {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        is_detached: bool,
    },
    RemoveWorktree(WorktreeRemoval),
    RemoveBranch(BranchRemoval),
    /// `operation` names the run for a `StopOperation`.
    RunHook {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        run: HookRun,
    },
    /// A hook or an add hung up on; nothing for one already ended.
    StopOperation {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
    },
    /// Replaces what this connection's git watch covers; its findings come
    /// as `GitState` events.
    WatchGit(GitWatchOrder),
    /// A watched worktree's status now, past the pace; also sent as an event
    /// where it changed.
    ReadStatus {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
    },
}

/// Pairs the app's answer with the helper's request it forwarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowAsk(pub(crate) u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RequestMessage {
    pub(crate) id: RequestId,
    pub(crate) body: RequestBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyBody {
    SessionOpened { session: SessionId },
    Attached { size: TerminalSize },
    FolderKind(FolderKind),
    Worktrees(Vec<ListedWorktree>),
    RemovalFacts(RemovalFacts),
    BlockingBranch(Option<String>),
    BranchRemoved(BranchOutcome),
    Status(Option<WorktreeStatus>),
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
    /// git refused, in its own words.
    #[error("{0}")]
    Git(String),
    #[error(transparent)]
    Hook(HookFailure),
    /// Ended by a `StopOperation`.
    #[error("stopped")]
    Stopped,
    #[error("the answer would not encode: {0}")]
    Unencodable(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReplyMessage {
    pub(crate) id: RequestId,
    pub(crate) result: Result<ReplyBody, RequestFailure>,
}

/// Something a daemon tells the clients attached to what it concerns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// A helper's request only a window answers, for the client that offered
    /// to answer them; its `WindowReply` goes back down the helper's socket.
    WindowRequest {
        ask: WindowAsk,
        request: ControlRequest,
    },
    /// What this connection's git watch found.
    GitState(GitStateEvent),
}

#[cfg(test)]
mod tests {
    use super::SessionState::{self, *};

    #[test]
    fn the_most_urgent_state_wins_with_a_failure_above_a_question() {
        assert_eq!(
            SessionState::most_urgent([Done, Waiting, Running]),
            Some(Waiting)
        );
        assert_eq!(SessionState::most_urgent([Waiting, Failed]), Some(Failed));
        assert_eq!(SessionState::most_urgent([Done, Running]), Some(Running));
        assert_eq!(SessionState::most_urgent([]), None);
    }
}
