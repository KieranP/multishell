//! What the app asks of a daemon. Each module that answers requests has an enum of its own, so
//! one added to it does not compile unanswered.

mod answers;
mod of_agents;
mod of_files;
mod of_tools;
mod of_worktrees;

use std::path::PathBuf;

use multishell_core::shared::terminal::{SessionColors, TerminalRules, TerminalSize};
use multishell_git::TextSearchQuery;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::messages::{RequestId, SessionId, SessionLaunch, WindowAsk};
use crate::control::{ControlReply, SessionStateReport, wire_uuid};
use crate::git_watch::GitWatchOrder;

pub(crate) use answers::Request;
pub(crate) use of_agents::{
    AgentRequest, AutoRename, ChangeAgentHooks, FindAgents, ReadAgentHooks,
};
pub(crate) use of_files::{
    FileRequest, IsFileGone, ListFiles, OpenFile, OpenLink, ReadFile, ReadFolder, ReadPageImage,
};
pub(crate) use of_tools::{AskLoginShellAgain, FindEditors, FindShells, ToolRequest};
pub(crate) use of_worktrees::{
    AddWorktree, FetchBase, FetchProject, HasChangesPastHead, HasFolder, JudgeRemoval,
    ListWorktrees, PlaceFiles, ReadBlockingBranch, ReadFolderKind, ReadNewWorktreeBranches,
    ReadRemovalFacts, ReadSharedSettings, ReadUnfinishedUpdate, ReadUpdateConflicts, RunHook,
    WorktreeRequest, WriteSharedSettings,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RequestMessage {
    pub(crate) id: RequestId,
    pub(crate) body: RequestBody,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RequestBody {
    Instruction(Instruction),
    OpenSession(SessionLaunch),
    Attach(Attach),
    FindSession(FindSession),
    ReadStatus(ReadStatus),
    ReadBranches(ReadBranches),
    ReadDebugCounts(ReadDebugCounts),
    WriteNote(WriteNote),
    SearchText(SearchText),
    Worktree(WorktreeRequest),
    Agent(AgentRequest),
    Tool(ToolRequest),
    File(FileRequest),
}

/// What is done in the order it is asked for, before the connection's next
/// frame is read, and has no answer but that it was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Instruction {
    Resize {
        session: SessionId,
        size: TerminalSize,
    },
    CloseSession {
        session: SessionId,
    },
    /// Done, too, where no session is the pane's.
    ClosePane {
        #[serde(with = "wire_uuid")]
        pane: Uuid,
    },
    /// Whether this client shows the session in the pane with the keyboard of
    /// a window being looked at.
    SetSeen {
        session: SessionId,
        is_seen: bool,
    },
    /// Whether this client shows the session's pane in a window that is not
    /// wholly covered, whichever pane has the keyboard.
    SetVisible {
        session: SessionId,
        is_visible: bool,
    },
    /// The colours its pane is now drawn in.
    SetColors {
        session: SessionId,
        colors: SessionColors,
    },
    /// The user's Ghostty settings were read again.
    SetRules {
        session: SessionId,
        rules: TerminalRules,
    },
    /// The user's own clear of the session's state.
    ClearState {
        session: SessionId,
    },
    /// Ghostty's `clear_screen` keybind, done to the session's terminal.
    ClearScreen {
        session: SessionId,
    },
    /// Ghostty's `reset` keybind, done to the session's terminal.
    ResetScreen {
        session: SessionId,
    },
    /// The worktree this client shows in a window being looked at, if any,
    /// which clears its own Done and keeps a new one from landing.
    SetSeenWorktree {
        #[serde(with = "multishell_core::shared::wire_path::option")]
        worktree: Option<PathBuf>,
    },
    /// The user's own clear of the dot a worktree's directory reports left.
    ClearWorktreeState {
        #[serde(with = "multishell_core::shared::wire_path")]
        worktree: PathBuf,
    },
    /// A report as a hook would send it, handled as the helper's socket
    /// handles one; `debug report` sends it to the pane's host.
    Report(Box<SessionStateReport>),
    /// This client answers the helper's requests only a window can, as
    /// `WindowRequest` events.
    AnswerWindowRequests,
    WindowReply {
        ask: WindowAsk,
        reply: ControlReply,
    },
    /// Stops serving the helper's socket and hangs up every session; answered
    /// once they are gone.
    ShutDown,
    /// A hook or an add hung up on; nothing for one already ended.
    StopOperation {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
    },
    /// Replaces what this connection's git watch covers; its findings come
    /// as `GitState` events.
    WatchGit(GitWatchOrder),
    /// The debug tools went off, so what `ReadDebugCounts` started recording stops.
    EndDebugCounts,
}

/// Answered with the session's size, then a snapshot frame, then its output
/// as it comes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Attach {
    pub(crate) session: SessionId,
}

/// Asked by the daemon of another build on the host, for an app that build serves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FindSession {
    /// One whose program has ended is not found, so the pane starts afresh.
    RunningIn(#[serde(with = "wire_uuid")] Uuid),
    /// Found though its program has ended, for its last screen.
    Named(SessionId),
}

/// A watched worktree's status now, past the pace; also sent as an event
/// where it changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadStatus {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
}

/// A watched project's branches and merges now, past the wait for the front;
/// answered once the events they moved are sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadBranches {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) project: PathBuf,
}

/// For the app's debug tools, which ask once a second while they are on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadDebugCounts;

/// A file in the host's drops directory for an agent there to read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WriteNote {
    pub(crate) name: String,
    pub(crate) text: String,
}

/// `operation` names the search for a `StopOperation`, which a newer query sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SearchText {
    #[serde(with = "wire_uuid")]
    pub(crate) operation: Uuid,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) query: TextSearchQuery,
}

impl RequestBody {
    /// The one session it is about, which another build's daemon may run.
    pub(crate) fn session(&self) -> Option<SessionId> {
        match self {
            RequestBody::Attach(Attach { session }) => Some(*session),
            RequestBody::Instruction(instruction) => instruction.session(),
            _ => None,
        }
    }
}

impl Instruction {
    fn session(&self) -> Option<SessionId> {
        match self {
            Instruction::Resize { session, .. }
            | Instruction::CloseSession { session }
            | Instruction::SetSeen { session, .. }
            | Instruction::SetVisible { session, .. }
            | Instruction::SetColors { session, .. }
            | Instruction::SetRules { session, .. }
            | Instruction::ClearState { session }
            | Instruction::ClearScreen { session }
            | Instruction::ResetScreen { session } => Some(*session),
            Instruction::ClosePane { .. }
            | Instruction::SetSeenWorktree { .. }
            | Instruction::ClearWorktreeState { .. }
            | Instruction::Report(_)
            | Instruction::AnswerWindowRequests
            | Instruction::WindowReply { .. }
            | Instruction::ShutDown
            | Instruction::StopOperation { .. }
            | Instruction::WatchGit(_)
            | Instruction::EndDebugCounts => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_read_off_the_wire_is_bounded_as_a_report_line_is() {
        let message = "m".repeat(5000);
        let body = format!(
            r#"{{"instruction":{{"report":{{"state":"running","message":"{message}","resumable":"-x","v":1}}}}}}"#
        );
        let Ok(RequestBody::Instruction(Instruction::Report(report))) =
            serde_json::from_str::<RequestBody>(&body)
        else {
            panic!("not read");
        };
        assert_eq!(report.resumable_conversation_id, None);
        assert!(report.message.unwrap().chars().count() < 5000);
    }
}
