use std::path::PathBuf;
use std::time::Duration;

use multishell_core::model::settings::ServiceIntegration;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agent_detection::HostAgents;
use crate::agent_hooks::{AgentHookChange, AgentHookFile, AgentHookRefusal};
use crate::auto_rename::{RenameOutcome, RenameRun};
use crate::control::{ControlReply, ControlRequest, SessionStateReport, bounded_report, wire_uuid};
use crate::debug_counts::DebugCounts;
use crate::editor_launch::{EditorRun, EditorRunFailure};
use crate::file_reading::{FileOpening, FileRead, FileReadOrder, ImageBytes, LinkOpening};
use crate::git::{
    FileListing, FileListingOrder, FolderEntry, FolderKind, ListedWorktree, NewWorktreeBranches,
    TextSearchFailure, TextSearchQuery, TextSearchResults, WorktreeStatus,
};
use crate::git_watch::{GitStateEvent, GitWatchOrder, SharedSettingsReading};
use crate::service_tools::ServiceToolStatus;
use crate::services::{
    CheckLog, MergeOptions, PullRequest, PullRequestCheck, PullRequestPageParts,
    PullRequestPageReading, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
    ServiceStandIn, ServiceWebPage,
};
use crate::shell_detection::HostShells;
use crate::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, BranchOutcome, BranchPush,
    BranchPushCheck, BranchPushRefusal, BranchRemoval, CheckedBaseUpdate, CheckedBranchPush,
    FilePlacing, FilesNotPlaced, FoundAtPath, HookFailure, HookRun, RemovalFacts, RemovalRefusal,
    UnfinishedUpdate, UpdateAbort, UpdateAbortOutcome, UpdateConflicts, WorktreeAddition,
    WorktreeRemoval,
};

/// A session on one daemon, never reused while it runs; each daemon counts
/// from a random start, so one started again gives no earlier id out.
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
    /// Run through the login shell for its PATH, `shell` taking over with its
    /// integration when it quits; `command` is run instead where both are set.
    #[serde(default)]
    pub tab_command: Option<Vec<String>>,
    /// A project action's sh script, run as a hook runs and before `shell` as
    /// a tab's command is, which it wins over. See Docs/design/actions.md.
    #[serde(default)]
    pub action_script: Option<String>,
    /// `None` is the daemon user's login shell.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub shell: Option<PathBuf>,
    #[serde(with = "crate::protocol::wire_path")]
    pub directory: PathBuf,
    pub size: TerminalSize,
    pub environment: Vec<(String, String)>,
    /// The catalogue agent the pane was opened as: the agent at its prompt
    /// until another says otherwise, and whose conversation it resumes by.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub colors: Option<SessionColors>,
    #[serde(default)]
    pub rules: TerminalRules,
}

/// Ghostty's own default, for the images of one of a terminal's two screens.
pub const DEFAULT_IMAGE_STORAGE_LIMIT: u32 = 320_000_000;

/// Ghostty's own default.
pub const DEFAULT_SCROLLBACK_BYTES: usize = 50_000_000;

/// What of the user's Ghostty settings the daemon's terminal answers programs
/// by, sent by the app as the daemon reads no settings of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalRules {
    /// In bytes of decoded pixels; 0 turns images off.
    pub image_storage_limit: u32,
    /// Whether an image may be named by a file or shared memory: only where
    /// the app's machine is this one, as the names are its user's to give.
    #[serde(default)]
    pub reads_named_images: bool,
    /// A joined emoji takes the cells Unicode gives it, not those of its parts.
    /// The app's copy of the screen goes by the same, or the two would differ.
    pub joins_graphemes: bool,
    pub color_reports: ColorReports,
    /// What a reattach can bring back; `usize::MAX` is no limit, 0 no scrollback.
    pub scrollback_bytes: usize,
    /// `None` is no limit.
    pub scrollback_lines: Option<usize>,
    /// Off by default, as a program could have its own title typed as a command.
    pub reports_title: bool,
    /// What a program sending ENQ is told; nothing where empty.
    pub enquiry_answer: String,
}

/// How a program asking for the terminal's colours (OSC 4, 10, 11 and 12) is
/// told each part of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorReports {
    /// It gets no answer.
    None,
    EightBit,
    #[default]
    SixteenBit,
}

impl Default for TerminalRules {
    fn default() -> TerminalRules {
        TerminalRules {
            image_storage_limit: DEFAULT_IMAGE_STORAGE_LIMIT,
            reads_named_images: false,
            joins_graphemes: true,
            color_reports: ColorReports::default(),
            scrollback_bytes: DEFAULT_SCROLLBACK_BYTES,
            scrollback_lines: None,
            reports_title: false,
            enquiry_answer: String::new(),
        }
    }
}

/// What a program that asks for the terminal's colours is told: those the
/// app draws its pane in, the daemon drawing nothing itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionColors {
    pub is_dark: bool,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    /// By slot from 0; a slot past its end keeps the standard colour.
    pub palette: Vec<[u8; 3]>,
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
}

/// What a session's shell, terminal, program and agent last said of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The title the program last set; `None` where it set none or cleared it.
    pub title: Option<String>,
    /// The directory the shell last reported.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub directory: Option<PathBuf>,
    pub state: Option<SessionState>,
    #[serde(default)]
    pub detail: StateDetail,
    /// The catalogue agent at the prompt: a program holding the pane, else one whose hooks reported
    /// while its process is up, else one typed there, else the agent the pane was opened as.
    #[serde(default)]
    pub agent: Option<String>,
    /// An agent, not a plain command, reported Working: what a close or a
    /// quit asks the user about.
    #[serde(default)]
    pub is_agent_working: bool,
    /// The conversation the pane's own agent last reported, which a
    /// relaunch resumes by.
    #[serde(default)]
    pub conversation: Option<String>,
    /// Where the pane's action stands; `None` for a pane opened without one.
    #[serde(default)]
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
    #[serde(default)]
    pub asks_question: bool,
    /// The workers out, oldest first.
    pub workers: Vec<WorkerSummary>,
}

/// One worker an agent has out; see Docs/design/agents/subagents.md.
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
    /// Seconds the finished command ran, where its source counted them.
    pub duration: Option<f64>,
    /// Another report about the same thing raises the banner.
    pub is_silent: bool,
    /// The agent waits on its own question, which the app words.
    pub asks_question: bool,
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
        worktree: Option<PathBuf>,
    },
    /// The user's own clear of the dot a worktree's directory reports left.
    ClearWorktreeState {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
    },
    /// A report as a hook would send it, handled as the helper's socket
    /// handles one; `debug report` sends it to the pane's host.
    Report(#[serde(deserialize_with = "bounded_report")] Box<SessionStateReport>),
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
    /// Answered off the connection's reading, as a dead mount may never answer.
    HasFolder {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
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
    /// From the project's default remote, deleted branches pruned.
    Fetch {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
    },
    /// What the New Worktree sheet offers to branch from or check out.
    NewWorktreeBranches {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        default_branch_override: Option<String>,
    },
    /// The local branch a new `branch` would clash with, before a hook runs.
    BlockingBranch {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        branch: String,
    },
    /// What refuses an update from the base, or asks about it, as of now.
    CheckBaseUpdate(BaseUpdateCheck),
    /// The base's own remote, and nothing for a local base.
    FetchBase {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        base_ref: String,
    },
    UpdateFromBase(BaseUpdate),
    /// The merge or rebase stopped there, with the paths it left unmerged.
    ReadUnfinishedUpdate {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
    },
    ReadUpdateConflicts {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
    },
    AbortUpdate(UpdateAbort),
    /// What a new pull request needs pushed first, the remote asked too.
    CheckBranchPush(BranchPushCheck),
    PushBranch(BranchPush),
    RemovalFacts {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        is_detached: bool,
    },
    /// What stands at the path, or why it cannot go, before a hook runs.
    JudgeRemoval {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
    },
    RemoveWorktree(WorktreeRemoval),
    RemoveBranch(BranchRemoval),
    /// `operation` names the run for a `StopOperation`.
    RunHook {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        run: HookRun,
    },
    /// One of a project's file lists put into a new worktree; `operation`
    /// names it for a `StopOperation`.
    PlaceFiles {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        placing: FilePlacing,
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
    /// A watched project's branches and merges now, past the wait for the
    /// front; answered once the events they moved are sent.
    ReadBranches {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
    },
    /// A project's `.multishell.json` read and confined now, for a create or a
    /// removal to use: the watch's last reading can be older than the file.
    ReadSharedSettings {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
    },
    /// The whole file replaced, answered with it as read back.
    WriteSharedSettings {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        text: String,
    },
    /// A file in the host's drops directory for an agent there to read.
    WriteNote {
        name: String,
        text: String,
    },
    /// Which catalogue agents are on the host's login shell PATH.
    FindAgents,
    /// Which catalogue editors have their command on the host's login shell
    /// PATH, as catalogue ids.
    FindEditors,
    /// An editor's command handed a worktree or a file, answered as it ends.
    RunEditor(EditorRun),
    /// The shells a tab there can start.
    FindShells,
    /// For the app's debug tools, which ask once a second while they are on.
    ReadDebugCounts,
    /// The tools went off, so what `ReadDebugCounts` started recording stops.
    EndDebugCounts,
    /// Answers for `gh` and `circleci` on this connection, `None` handing back to the tools;
    /// answered once the projects in view are read again and their events sent.
    StandInServices(Option<Box<ServiceStandIn>>),
    /// What `gh` and `circleci` say of their version and login there.
    ReadServiceTools,
    /// The address of a page on a service's site, which the app opens: a
    /// browser on this host may be nobody's desktop.
    FindWebPage {
        #[serde(with = "crate::protocol::wire_path")]
        folder: PathBuf,
        page: ServiceWebPage,
    },
    /// How the pull request at `page` may be merged, and what would be written.
    ReadMergeOptions {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        page: String,
        number: u64,
    },
    /// What its page lists, read once now wherever the panel is.
    ReadPullRequestPage {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        pull_request: Box<PullRequest>,
        parts: PullRequestPageParts,
    },
    /// The end of each check's log, of the pull request at `page`.
    ReadCheckLogs {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        page: String,
        checks: Vec<PullRequestCheck>,
    },
    /// Never sent again by itself: a merge cannot be undone.
    WriteToPullRequest {
        #[serde(with = "crate::protocol::wire_path")]
        project: PathBuf,
        page: String,
        write: PullRequestWrite,
    },
    /// `operation` names the run for a `StopOperation`, which removing the
    /// worktree or quitting sends.
    AutoRename {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        run: RenameRun,
    },
    /// What the Files panel lists of a worktree.
    ListFiles {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        order: FileListingOrder,
    },
    /// One level of a folder git ignores whole, `folder` relative to `worktree`.
    ReadFolder {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        folder: String,
    },
    /// `operation` names the search for a `StopOperation`, which a newer
    /// query sends.
    SearchText {
        #[serde(with = "wire_uuid")]
        operation: Uuid,
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        query: TextSearchQuery,
    },
    /// What a click on a file opens it as, `path` relative to `worktree`.
    OpenFile {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        path: String,
    },
    /// What a path or `file:` URL clicked in a pane opens, a relative one
    /// looked for from `directory`.
    OpenLink {
        #[serde(with = "crate::protocol::wire_path")]
        directory: PathBuf,
        link: String,
    },
    /// A file tab's file against its committed side.
    ReadFile {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        path: String,
        order: FileReadOrder,
    },
    /// Whether a hidden file tab's file is gone, cheaper than its whole read.
    IsFileGone {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        path: String,
    },
    /// An image a file's rendered page draws, `path` relative to `worktree`.
    ReadPageImage {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        path: String,
    },
    /// Each agent's hook file on the host and whether ours are in it.
    ReadAgentHooks,
    /// Answered with every agent's file as the change left it.
    ChangeAgentHooks {
        agent: String,
        change: AgentHookChange,
    },
    /// The host's login shell run again, as what it has installed is refreshed;
    /// every later request finds its tools on the PATH it gives.
    AskLoginShellAgain,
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
    SessionOpened {
        session: SessionId,
    },
    Attached {
        size: TerminalSize,
    },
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
    ServiceTools(Vec<(ServiceIntegration, ServiceToolStatus)>),
    WebPage(Result<String, ServiceReadFailure>),
    MergeOptions(Result<MergeOptions, ServiceReadFailure>),
    /// `None` for a part not asked for.
    PullRequestPage(Box<PullRequestPageReading>),
    /// In the order asked.
    CheckLogs(Vec<CheckLog>),
    PullRequestWriteEnded(PullRequestWriteEnd),
    Renamed(RenameOutcome),
    /// The entries a file list skipped for naming somewhere else.
    FilesPlaced {
        skipped: Vec<String>,
    },
    SharedSettings(SharedSettingsReading),
    NoteWritten {
        #[serde(with = "crate::protocol::wire_path")]
        file: PathBuf,
    },
    Files(Box<FileListing>),
    FolderEntries(Vec<FolderEntry>),
    TextFound(Result<TextSearchResults, TextSearchFailure>),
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
    /// git refused, in its own words.
    #[error("{0}")]
    Git(String),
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
    /// A request kind this daemon routes to no answer.
    #[error("the daemon has no answer for this request")]
    Unanswerable,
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
        #[serde(with = "crate::protocol::wire_path::option")]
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
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        state: Option<SessionState>,
        detail: StateDetail,
    },
    WorktreeNews {
        #[serde(with = "crate::protocol::wire_path")]
        worktree: PathBuf,
        news: StateNews,
    },
}

#[cfg(test)]
mod tests {
    use super::RequestBody;
    use super::SessionState::{self, *};

    #[test]
    fn a_report_read_off_the_wire_is_bounded_as_a_report_line_is() {
        let message = "m".repeat(5000);
        let body = format!(
            r#"{{"report":{{"state":"running","message":"{message}","resumable":"-x","v":1}}}}"#
        );
        let Ok(RequestBody::Report(report)) = serde_json::from_str::<RequestBody>(&body) else {
            panic!("not read");
        };
        assert_eq!(report.resumable_conversation_id, None);
        assert!(report.message.unwrap().chars().count() < 5000);
    }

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
