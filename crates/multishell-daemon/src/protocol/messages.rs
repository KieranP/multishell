use std::path::PathBuf;
use std::time::Duration;

use multishell_core::shared::terminal::{SessionColors, TerminalRules, TerminalSize};
use multishell_git::{
    FileListing, FolderContents, FolderKind, GitRefusal, ListedWorktree, NetworkFailure,
    NewWorktreeBranches, TextSearchEnd, TextSearchFailure, TextSearchFileHits, UnfinishedUpdate,
    WorktreeStatus,
};
use multishell_subprocess::program_exit::ProgramExit;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent_detection::HostAgents;
use crate::agent_hooks::{AgentHookFile, AgentHookRefusal};
use crate::auto_rename::RenameOutcome;
use crate::control::{ControlRequest, ReportedState, wire_uuid};
use crate::debug_counts::DebugCounts;
use crate::editor_launch::EditorRunFailure;
use crate::file_reading::{FileOpening, FileRead, ImageBytes, LinkOpening};
use crate::git_watch::{GitStateEvent, SharedSettingsReading};
use crate::repository_facts::RepositoryFacts;
use crate::shell_detection::HostShells;
use crate::worktrees::{
    BaseUpdateOutcome, BaseUpdateRefusal, BranchOutcome, BranchPushRefusal, CheckedBaseUpdate,
    CheckedBranchPush, FilesNotPlaced, FoundAtPath, HookFailure, RemovalFacts, RemovalRefusal,
    UpdateAbortOutcome, UpdateConflicts,
};

/// A session on one daemon, never reused while it runs; each daemon counts
/// from a random start, so one started again gives no earlier id out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub(crate) u64);

/// Pairs a reply with its request, unique per connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct RequestId(pub(crate) u64);

/// A program and its arguments, run in place of the login shell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchCommand {
    #[serde(with = "multishell_core::shared::wire_path")]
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
    pub runs: SessionProgram,
    /// `None` is the daemon user's login shell.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub shell: Option<PathBuf>,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub directory: PathBuf,
    pub size: TerminalSize,
    pub environment: Vec<(String, String)>,
    /// The catalogue agent the pane was opened as: the agent at its prompt
    /// until another says otherwise, and whose conversation it resumes by.
    pub agent: Option<String>,
    pub colors: Option<SessionColors>,
    pub rules: TerminalRules,
}

/// What a new session runs. All but `Command` leave the launch's shell at a prompt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionProgram {
    /// The launch's shell alone, with its integration.
    Shell,
    /// In place of the shell.
    Command(LaunchCommand),
    /// Run through the login shell for its PATH before the launch's shell.
    TabCommand(Vec<String>),
    /// A project action's sh script, run as a hook runs and before the
    /// launch's shell. See docs/design/actions.md.
    ActionScript(String),
}

/// What the output sent next asks of the clipboard, which only the app has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardRequest {
    pub reads_contents: bool,
    /// A read of only the types on offer, which shows none of the contents.
    pub lists_types: bool,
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

    /// As a report of it spells it.
    pub fn word(self) -> &'static str {
        match self {
            SessionState::Running => ReportedState::Running,
            SessionState::Waiting => ReportedState::Attention,
            SessionState::Done => ReportedState::Done,
            SessionState::Failed => ReportedState::Error,
        }
        .word()
    }
}

/// What a session's shell, terminal, program and agent last said of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The title the program last set; `None` where it set none or cleared it.
    pub title: Option<String>,
    /// The directory the shell last reported.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub directory: Option<PathBuf>,
    pub state: Option<SessionState>,
    pub detail: StateDetail,
    /// The catalogue agent at the prompt: a program holding the pane, else one whose hooks reported
    /// while its process is up, else one typed there, else the agent the pane was opened as.
    pub agent: Option<String>,
    /// An agent, not a plain command, reported Working: what a close or a
    /// quit asks the user about.
    pub is_agent_working: bool,
    /// The conversation the pane's own agent last reported, which a
    /// relaunch resumes by.
    pub conversation: Option<String>,
    /// Where the pane's action stands; `None` for a pane opened without one.
    pub action_run: Option<ActionRun>,
}

/// A project action's own run, from its launch to its end mark, apart from
/// the state of whatever its tab's shell runs after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRun {
    /// How long before sending it was launched.
    Running {
        age: Duration,
    },
    Ended,
}

/// What a pane's or a worktree's dot says beyond its state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDetail {
    /// How long before sending the state last changed; a duration rather
    /// than a time, so a remote host's clock does not matter.
    pub age: Option<Duration>,
    /// The words the report gave with the state, while that state stands.
    pub message: Option<String>,
    /// The agent waits on its own question, which the app words in place
    /// of `message`.
    pub asks_question: bool,
    /// The workers out, oldest first.
    pub workers: Vec<WorkerSummary>,
}

/// One worker an agent has out; see docs/design/agents/subagents.md.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSummary {
    pub id: String,
    /// What the agent calls the kind, where a report said.
    pub kind: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// The worker that launched it, drawn above it.
    pub parent: Option<String>,
    /// How long before sending it started.
    pub age: Option<Duration>,
    /// How many workers share its place, above one only for unnamed ones.
    pub occurrences: u32,
    /// A shell the agent backgrounded, counted apart from subagents.
    pub is_shell: bool,
    /// Killed or failed, drawn so until swept.
    pub has_failed: bool,
}

/// A change of a dot worth telling the user of, once, as it happens. The
/// app decides whether it raises a banner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StateNews {
    pub state: SessionState,
    pub message: Option<String>,
    /// How long the finished command ran, where its source counted it.
    pub duration: Option<Duration>,
    /// Another report about the same thing raises the banner.
    pub is_silent: bool,
    /// The agent waits on its own question, which the app words.
    pub asks_question: bool,
}

/// Pairs the app's answer with the helper's request it forwarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowAsk(pub(crate) u64);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyBody {
    SessionOpened(SessionId),
    /// The session's size, ahead of its snapshot.
    Attached(TerminalSize),
    FolderKind(FolderKind),
    HasFolder(bool),
    Worktrees(Vec<ListedWorktree>),
    BaseUpdateChecked(Result<CheckedBaseUpdate, BaseUpdateRefusal>),
    BaseUpdateRan(BaseUpdateOutcome),
    UnfinishedUpdate(Option<UnfinishedUpdate>),
    UpdateConflicts(Option<UpdateConflicts>),
    UpdateAbortRan(UpdateAbortOutcome),
    BranchPushChecked(Result<CheckedBranchPush, BranchPushRefusal>),
    RemovalFacts(RemovalFacts),
    FoundAtPath(FoundAtPath),
    BlockingBranch(Option<String>),
    NewWorktreeBranches(NewWorktreeBranches),
    BranchRemoved(BranchOutcome),
    Status(Option<WorktreeStatus>),
    Agents(HostAgents),
    Editors(Vec<String>),
    EditorRan(Result<(), EditorRunFailure>),
    Shells(HostShells),
    DebugCounts(DebugCounts),
    Repository(Option<Box<RepositoryFacts>>),
    /// `None` where git could not say.
    HasChangesPastHead(Option<bool>),
    Renamed(RenameOutcome),
    /// The entries a file list skipped for naming somewhere else.
    FilesPlaced(Vec<String>),
    SharedSettings(SharedSettingsReading),
    NoteWritten(#[serde(with = "multishell_core::shared::wire_path")] PathBuf),
    Files(Box<FileListing>),
    FolderContents(FolderContents),
    TextSearched(Result<TextSearchEnd, TextSearchFailure>),
    FileOpening(FileOpening),
    LinkOpening(LinkOpening),
    FileRead(Box<FileRead>),
    IsFileGone(bool),
    /// `None` for one the page may not draw, or none there.
    PageImage(Option<ImageBytes>),
    AgentHooks(Vec<AgentHookFile>),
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
    /// The session could not start for want of a file descriptor, by its errno.
    #[error("too many files are open")]
    TooManyOpenFiles { errno: i32 },
    #[error("the daemon is shutting down")]
    ShuttingDown,
    #[error(transparent)]
    Git(#[from] GitRefusal),
    #[error("git is not on the PATH")]
    NoGit,
    /// The remote never answered, or waited on a password.
    #[error("the remote did not answer in time")]
    RemoteTimedOut,
    /// No remote git lists holds the base, named short, so it would be stale.
    #[error("no remote lists {0}")]
    BaseRemoteMissing(String),
    /// Another git held the index before an update began, in git's words.
    #[error("{0}")]
    IndexLocked(String),
    #[error(transparent)]
    NotRemoved(RemovalRefusal),
    #[error(transparent)]
    Hook(HookFailure),
    #[error(transparent)]
    Files(FilesNotPlaced),
    #[error("{0}")]
    FileNotWritten(String),
    #[error(transparent)]
    AgentHooks(AgentHookRefusal),
    /// Ended by a `StopOperation`.
    #[error("stopped")]
    Stopped,
    #[error("the answer would not encode: {0}")]
    Unencodable(String),
    #[error("this host's daemon keeps no drops directory")]
    NoDropsDirectory,
}

impl From<NetworkFailure> for RequestFailure {
    fn from(failure: NetworkFailure) -> RequestFailure {
        match failure {
            NetworkFailure::Refused(refusal) => RequestFailure::Git(refusal),
            NetworkFailure::TimedOut => RequestFailure::RemoteTimedOut,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReplyMessage {
    pub(crate) id: RequestId,
    pub(crate) result: Result<ReplyBody, RequestFailure>,
}

/// Something a daemon tells the clients attached to what it concerns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Event {
    /// The last of its output has been sent before this. No exit is one that a
    /// Mac's `login` hides, as it answers 0 for whatever ran under it.
    SessionExited {
        session: SessionId,
        exit: Option<ProgramExit>,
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
    /// The helper behind `ask` hung up before its answer.
    WindowRequestWithdrawn { ask: WindowAsk },
    /// What this connection's git watch found.
    GitState(GitStateEvent),
    /// A change of a session's dot worth a banner, sent once as it lands.
    SessionNews { session: SessionId, news: StateNews },
    /// Where the agent at the session's prompt now says it runs; `None` once
    /// it has left. Apart from the summary, so a move redraws nothing.
    AgentDirectoryMoved {
        session: SessionId,
        #[serde(with = "multishell_core::shared::wire_path::option")]
        directory: Option<PathBuf>,
    },
    /// Sent to one client, just ahead of the output it is about, for that
    /// client's own terminal to answer as it reads the output.
    ClipboardRequested {
        session: SessionId,
        request: ClipboardRequest,
    },
    /// Whether the session's program reads a line it does not echo, as a
    /// password prompt does.
    PasswordPrompt { session: SessionId, is_up: bool },
    /// The state a report naming only a directory left on the deepest
    /// watched worktree holding it; `None` once nothing stands there.
    WorktreeChanged {
        #[serde(with = "multishell_core::shared::wire_path")]
        worktree: PathBuf,
        state: Option<SessionState>,
        detail: StateDetail,
    },
    WorktreeNews {
        #[serde(with = "multishell_core::shared::wire_path")]
        worktree: PathBuf,
        news: StateNews,
    },
    /// What a text search found since the last of these, sent ahead of the
    /// request's reply.
    TextFound {
        request: RequestId,
        files: Vec<TextSearchFileHits>,
    },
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
