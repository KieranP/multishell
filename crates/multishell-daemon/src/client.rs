//! The app's side of a connection to one host's daemon.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use multishell_core::model::settings::ServiceIntegration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use uuid::Uuid;

use crate::agent_detection::HostAgents;
use crate::agent_hooks::{AgentHookChange, AgentHookFile};
use crate::auto_rename::{RenameOutcome, RenameRun};
use crate::control::{ControlReply, ControlRequest, SessionStateReport};
use crate::debug_counts::DebugCounts;
use crate::editor_launch::{EditorRun, EditorRunFailure};
use crate::file_reading::{FileOpening, FileRead, FileReadOrder, ImageBytes, LinkOpening};
use crate::git::{
    FileListing, FileListingOrder, FolderEntry, FolderKind, ListedWorktree, NewWorktreeBranches,
    TextSearchFailure, TextSearchQuery, TextSearchResults, WorktreeStatus,
};
use crate::git_watch::{GitStateEvent, GitWatchOrder, SharedSettingsReading};
use crate::protocol::{
    ClipboardRequest, Event, Frame, FrameError, HandshakeError, Hello, ReplyBody, RequestBody,
    RequestFailure, RequestId, RequestMessage, SessionColors, SessionExit, SessionId,
    SessionLaunch, SessionState, SessionSummary, StateDetail, StateNews, TerminalRules,
    TerminalSize, WindowAsk, read_frame, write_frame,
};
use crate::service_tools::ServiceToolStatus;
use crate::services::{
    CheckLog, MergeOptions, PullRequest, PullRequestCheck, PullRequestPageParts,
    PullRequestPageReading, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
    ServiceStandIn, ServiceWebPage,
};
use crate::shell_detection::HostShells;
use crate::terminal_snapshot;
use crate::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, BranchOutcome, BranchPush,
    BranchPushCheck, BranchPushRefusal, BranchRemoval, CheckedBaseUpdate, CheckedBranchPush,
    FilePlacing, FoundAtPath, HookRun, RemovalFacts, UnfinishedUpdate, UpdateAbort,
    UpdateAbortOutcome, UpdateConflicts, WorktreeAddition, WorktreeRemoval,
};

/// Updates buffered for one session before the connection waits for the app, as few as the
/// daemon's queue holds and for its reason.
const SESSION_UPDATES: usize = 8;
/// A paste goes in frames of at most this, well inside the frame limit.
const INPUT_CHUNK: usize = 64 * 1024;
/// Git state kept for the first listener, as a reconnect's comes before the
/// app has taken it over; past this many, the rest are dropped.
const EARLY_GIT_EVENTS: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("the daemon could not start: {0}")]
    DaemonDidNotStart(#[source] io::Error),
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    #[error(transparent)]
    Refused(#[from] RequestFailure),
    #[error("the connection to the daemon has closed")]
    Disconnected,
    #[error("the daemon answered with a reply of another request's kind")]
    UnexpectedReply,
}

/// What an attached session sends, in order: one snapshot and its summary,
/// then its output and each change to the summary, then its exit.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionUpdate {
    /// The whole terminal at the attach's size, for `terminal_snapshot::restored`.
    Snapshot(Vec<u8>),
    Output(Vec<u8>),
    Changed(SessionSummary),
    /// A change of the dot worth a banner, as it landed; never in a snapshot.
    News(StateNews),
    /// Where the agent at the prompt says it runs, told on attaching where it
    /// has; `None` once it has left.
    AgentDirectoryMoved(Option<PathBuf>),
    /// The next `Output` asks this of the clipboard, and this client is the
    /// one to answer it.
    ClipboardRequested(ClipboardRequest),
    /// Whether the program reads a line it does not echo; told on attaching
    /// where it does.
    PasswordPrompt(bool),
    Exited(SessionExit),
}

/// What a report naming only a directory left on a watched worktree.
#[derive(Clone, Debug, PartialEq)]
pub enum WorktreeStateEvent {
    Changed {
        worktree: PathBuf,
        state: Option<SessionState>,
        detail: StateDetail,
    },
    News {
        worktree: PathBuf,
        news: StateNews,
    },
}

/// A helper's request only a window answers, which `Client::answer_window_request` answers.
#[derive(Clone, Debug)]
pub struct WindowRequest {
    pub ask: WindowAsk,
    pub request: ControlRequest,
    is_withdrawn: watch::Receiver<bool>,
}

impl WindowRequest {
    /// Whether the helper that asked has hung up unanswered, read when called.
    pub fn withdrawal_check(&self) -> impl Fn() -> bool + use<> {
        let is_withdrawn = self.is_withdrawn.clone();
        move || *is_withdrawn.borrow()
    }

    /// Ends once the helper that asked hangs up unanswered, as its Ctrl-C does;
    /// never for one answered first.
    pub fn withdrawn(&self) -> impl Future<Output = ()> + use<> {
        let mut is_withdrawn = self.is_withdrawn.clone();
        async move {
            if is_withdrawn
                .wait_for(|is_withdrawn| *is_withdrawn)
                .await
                .is_err()
            {
                std::future::pending::<()>().await;
            }
        }
    }
}

pub struct Attachment {
    /// The size the snapshot was taken at.
    pub size: TerminalSize,
    pub updates: mpsc::Receiver<SessionUpdate>,
}

type ReplySender = oneshot::Sender<Result<ReplyBody, RequestFailure>>;

#[derive(Default)]
struct PendingReplies {
    waiting: HashMap<RequestId, ReplySender>,
    /// Set when the connection closes; no reply can come after it.
    is_disconnected: bool,
}
type SessionStreams = HashMap<SessionId, SessionRoute>;

/// One attachment's updates, and a wake for a delivery waiting on room in
/// them, so an attachment let go of unread never holds the connection.
#[derive(Clone)]
struct SessionRoute {
    updates: mpsc::Sender<SessionUpdate>,
    let_go: Arc<Notify>,
}

impl SessionRoute {
    fn let_go(&self) {
        self.let_go.notify_one();
    }
}

#[derive(Default)]
struct GitStateRoute {
    events: Option<mpsc::UnboundedSender<GitStateEvent>>,
    early: Vec<GitStateEvent>,
}

/// Each worktree's state is kept as it changes, so whoever takes the events
/// over, however late, starts from what stands.
#[derive(Default)]
struct WorktreeStateRoute {
    events: Option<mpsc::UnboundedSender<WorktreeStateEvent>>,
    standing: HashMap<PathBuf, (SessionState, StateDetail)>,
}

struct Routes {
    replies: Mutex<PendingReplies>,
    sessions: Mutex<SessionStreams>,
    window_requests: Mutex<Option<mpsc::UnboundedSender<WindowRequest>>>,
    /// Each unanswered window request's, dropped with its answer.
    withdrawals: Mutex<HashMap<WindowAsk, watch::Sender<bool>>>,
    git_state: Mutex<GitStateRoute>,
    worktree_states: Mutex<WorktreeStateRoute>,
    /// Set once the daemon's side of the stream has ended.
    is_closed: watch::Sender<bool>,
}

impl Default for Routes {
    fn default() -> Routes {
        Routes {
            replies: Mutex::default(),
            sessions: Mutex::default(),
            window_requests: Mutex::default(),
            withdrawals: Mutex::default(),
            git_state: Mutex::default(),
            worktree_states: Mutex::default(),
            is_closed: watch::Sender::new(false),
        }
    }
}

/// Cheap to clone; every clone speaks over the one connection.
#[derive(Clone)]
pub struct Client {
    /// Unbounded so a send happens as it is called, keeping keys in order.
    outgoing: mpsc::UnboundedSender<Frame>,
    routes: Arc<Routes>,
    next_request: Arc<AtomicU64>,
    home: Option<Arc<Path>>,
}

impl Client {
    /// Says hello and checks the daemon's, then reads and writes in tasks on
    /// the current tokio runtime.
    pub(crate) async fn connect<S>(stream: S) -> Result<Client, ClientError>
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (mut reader, mut writer) = tokio::io::split(stream);
        write_frame(&mut writer, &Frame::Hello(Hello::ours())).await?;
        let Some(Frame::Hello(hello)) = read_frame(&mut reader).await? else {
            return Err(HandshakeError::NoHello.into());
        };
        hello.check()?;
        let (outgoing, mut queued) = mpsc::unbounded_channel::<Frame>();
        let routes = Arc::new(Routes::default());
        let writing_routes = routes.clone();
        tokio::spawn(async move {
            while let Some(frame) = queued.recv().await {
                match write_frame(&mut writer, &frame).await {
                    Err(FrameError::Unencodable(error)) => writing_routes.fail(&frame, &error),
                    // Nothing more reaches the daemon, so every wait for it ends now.
                    Err(_) => {
                        writing_routes.disconnect();
                        break;
                    }
                    Ok(()) => {}
                }
            }
            // The read half keeps the stream open, so only this tells the daemon.
            let _closed_already = writer.shutdown().await;
        });
        let reading_routes = routes.clone();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_frame(&mut reader).await {
                reading_routes.deliver(frame).await;
            }
            reading_routes.disconnect();
        });
        Ok(Client {
            outgoing,
            routes,
            next_request: Arc::new(AtomicU64::new(1)),
            home: hello.home.map(Arc::from),
        })
    }

    /// The daemon's home folder, where `~` leads on its host.
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    pub async fn open_session(&self, launch: SessionLaunch) -> Result<SessionId, ClientError> {
        match self.request(RequestBody::OpenSession(launch)).await? {
            ReplyBody::SessionOpened { session } => Ok(session),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// The session's size and its updates, the snapshot first.
    pub async fn attach(&self, session: SessionId) -> Result<Attachment, ClientError> {
        let (sender, updates) = mpsc::channel(SESSION_UPDATES);
        let route = SessionRoute {
            updates: sender,
            let_go: Arc::default(),
        };
        if let Some(earlier) = self.routes.sessions().insert(session, route) {
            earlier.let_go();
        }
        let reply = self.request(RequestBody::Attach { session }).await;
        match reply {
            Ok(ReplyBody::Attached { size }) => Ok(Attachment { size, updates }),
            other => {
                self.routes.remove_session(session);
                Err(other.err().unwrap_or(ClientError::UnexpectedReply))
            }
        }
    }

    /// What `directory` on this host is to git.
    pub async fn folder_kind(&self, directory: PathBuf) -> Result<FolderKind, ClientError> {
        match self.request(RequestBody::FolderKind { directory }).await? {
            ReplyBody::FolderKind(kind) => Ok(kind),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Whether anything is at `folder` on this host, one it may not read included.
    pub async fn has_folder(&self, folder: PathBuf) -> Result<bool, ClientError> {
        match self.request(RequestBody::HasFolder { folder }).await? {
            ReplyBody::HasFolder(is_present) => Ok(is_present),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// The project's worktrees as git lists them, refused where git's answer
    /// could drop every tab: empty, or another repository's.
    pub async fn list_worktrees(
        &self,
        project: PathBuf,
    ) -> Result<Vec<ListedWorktree>, ClientError> {
        match self.request(RequestBody::ListWorktrees { project }).await? {
            ReplyBody::Worktrees(worktrees) => Ok(worktrees),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `operation` names the add, so `stop_operation` can end it.
    pub async fn add_worktree(
        &self,
        operation: Uuid,
        addition: WorktreeAddition,
    ) -> Result<(), ClientError> {
        let body = RequestBody::AddWorktree {
            operation,
            addition,
        };
        match self.request(body).await? {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// The project's default remote fetched, `RequestFailure::RemoteTimedOut`
    /// where it never answered.
    pub async fn fetch(&self, project: PathBuf) -> Result<(), ClientError> {
        match self.request(RequestBody::Fetch { project }).await? {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub async fn check_branch_push(
        &self,
        check: BranchPushCheck,
    ) -> Result<Result<CheckedBranchPush, BranchPushRefusal>, ClientError> {
        match self.request(RequestBody::CheckBranchPush(check)).await? {
            ReplyBody::BranchPushChecked(checked) => Ok(checked),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `RequestFailure::RemoteTimedOut` where it never answered.
    pub async fn push_branch(&self, push: BranchPush) -> Result<(), ClientError> {
        match self.request(RequestBody::PushBranch(push)).await? {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub async fn new_worktree_branches(
        &self,
        project: PathBuf,
        default_branch_override: Option<String>,
    ) -> Result<NewWorktreeBranches, ClientError> {
        let body = RequestBody::NewWorktreeBranches {
            project,
            default_branch_override,
        };
        match self.request(body).await? {
            ReplyBody::NewWorktreeBranches(read) => Ok(read),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub async fn blocking_branch(
        &self,
        project: PathBuf,
        branch: String,
    ) -> Result<Option<String>, ClientError> {
        match self
            .request(RequestBody::BlockingBranch { project, branch })
            .await?
        {
            ReplyBody::BlockingBranch(existing) => Ok(existing),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Asked before an update's question and again after its fetch.
    pub async fn check_base_update(
        &self,
        asked: BaseUpdateCheck,
    ) -> Result<Result<CheckedBaseUpdate, BaseUpdateRefusal>, ClientError> {
        match self.request(RequestBody::CheckBaseUpdate(asked)).await? {
            ReplyBody::BaseUpdateChecked(checked) => Ok(checked),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `RequestFailure::BaseRemoteMissing` where no remote holds it any more.
    pub async fn fetch_base(&self, worktree: PathBuf, base_ref: String) -> Result<(), ClientError> {
        let body = RequestBody::FetchBase { worktree, base_ref };
        match self.request(body).await? {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `RequestFailure::IndexLocked` where another git held the index.
    pub async fn update_from_base(
        &self,
        update: BaseUpdate,
    ) -> Result<BaseUpdateOutcome, ClientError> {
        match self.request(RequestBody::UpdateFromBase(update)).await? {
            ReplyBody::BaseUpdateRan(outcome) => Ok(outcome),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Leaves its conflicts out, so it can be aborted where git cannot list them.
    pub async fn read_unfinished_update(
        &self,
        worktree: PathBuf,
    ) -> Result<Option<UnfinishedUpdate>, ClientError> {
        let body = RequestBody::ReadUnfinishedUpdate { worktree };
        match self.request(body).await? {
            ReplyBody::UnfinishedUpdate(stop) => Ok(stop),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Asked before the conflicts are handed to an agent.
    pub async fn read_update_conflicts(
        &self,
        worktree: PathBuf,
    ) -> Result<Option<UpdateConflicts>, ClientError> {
        let body = RequestBody::ReadUpdateConflicts { worktree };
        match self.request(body).await? {
            ReplyBody::UpdateConflicts(conflicts) => Ok(conflicts),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `RequestFailure::IndexLocked` where another git held the index.
    pub async fn abort_update(
        &self,
        abort: UpdateAbort,
    ) -> Result<UpdateAbortOutcome, ClientError> {
        match self.request(RequestBody::AbortUpdate(abort)).await? {
            ReplyBody::UpdateAbortRan(outcome) => Ok(outcome),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub async fn removal_facts(
        &self,
        folder: PathBuf,
        is_detached: bool,
    ) -> Result<RemovalFacts, ClientError> {
        let body = RequestBody::RemovalFacts {
            folder,
            is_detached,
        };
        match self.request(body).await? {
            ReplyBody::RemovalFacts(facts) => Ok(facts),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Asked before the pre-delete hook runs; `RequestFailure::NotRemoved` where
    /// the removal would be refused.
    pub async fn judge_removal(
        &self,
        project: PathBuf,
        folder: PathBuf,
    ) -> Result<FoundAtPath, ClientError> {
        let body = RequestBody::JudgeRemoval { project, folder };
        match self.request(body).await? {
            ReplyBody::FoundAtPath(found) => Ok(found),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// What it found at the path as it went.
    pub async fn remove_worktree(
        &self,
        removal: WorktreeRemoval,
    ) -> Result<FoundAtPath, ClientError> {
        match self.request(RequestBody::RemoveWorktree(removal)).await? {
            ReplyBody::FoundAtPath(found) => Ok(found),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub async fn remove_branch(
        &self,
        removal: BranchRemoval,
    ) -> Result<BranchOutcome, ClientError> {
        match self.request(RequestBody::RemoveBranch(removal)).await? {
            ReplyBody::BranchRemoved(outcome) => Ok(outcome),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `operation` names the run, so `stop_operation` can end it.
    pub async fn run_hook(&self, operation: Uuid, run: HookRun) -> Result<(), ClientError> {
        match self
            .request(RequestBody::RunHook { operation, run })
            .await?
        {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// `operation` names the list's run, so `stop_operation` can end it.
    /// Returns the entries skipped for naming somewhere else.
    pub async fn place_files(
        &self,
        operation: Uuid,
        placing: FilePlacing,
    ) -> Result<Vec<String>, ClientError> {
        match self
            .request(RequestBody::PlaceFiles { operation, placing })
            .await?
        {
            ReplyBody::FilesPlaced { skipped } => Ok(skipped),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    pub fn stop_operation(
        &self,
        operation: Uuid,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::StopOperation { operation });
        async move { reply.await.map(drop) }
    }

    pub fn send_input(&self, session: SessionId, bytes: Vec<u8>) -> Result<(), ClientError> {
        for chunk in bytes.chunks(INPUT_CHUNK) {
            self.outgoing
                .send(Frame::Input {
                    session,
                    bytes: chunk.to_vec(),
                })
                .map_err(|_| ClientError::Disconnected)?;
        }
        Ok(())
    }

    /// Sent as it is called, so resizes arrive in the order they were made.
    pub fn resize(
        &self,
        session: SessionId,
        size: TerminalSize,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::Resize { session, size });
        async move { reply.await.map(|_| ()) }
    }

    /// Whether the session is in the pane with the keyboard of a window being
    /// looked at, which clears a Done and keeps a new one from landing.
    pub fn set_seen(
        &self,
        session: SessionId,
        is_seen: bool,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::SetSeen { session, is_seen });
        async move { reply.await.map(|_| ()) }
    }

    /// The worktree shown in a window being looked at, which clears its own
    /// Done and keeps a new one from landing; `None` where none is.
    pub fn set_seen_worktree(
        &self,
        worktree: Option<PathBuf>,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::SetSeenWorktree { worktree });
        async move { reply.await.map(|_| ()) }
    }

    /// The user's own clear of the dot reports naming only a directory left
    /// on the worktree.
    pub fn clear_worktree_state(
        &self,
        worktree: PathBuf,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ClearWorktreeState { worktree });
        async move { reply.await.map(|_| ()) }
    }

    /// The colours the session's pane is now drawn in, for a program that asks.
    pub fn set_colors(
        &self,
        session: SessionId,
        colors: SessionColors,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::SetColors { session, colors });
        async move { reply.await.map(|_| ()) }
    }

    /// The user's Ghostty settings were read again.
    pub fn set_rules(
        &self,
        session: SessionId,
        rules: TerminalRules,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::SetRules { session, rules });
        async move { reply.await.map(|_| ()) }
    }

    /// The user's own clear of the session's dot.
    pub fn clear_state(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ClearState { session });
        async move { reply.await.map(|_| ()) }
    }

    /// Ghostty's `clear_screen`; the cleared screen arrives as output.
    pub fn clear_screen(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ClearScreen { session });
        async move { reply.await.map(|_| ()) }
    }

    /// Ghostty's `reset`; the reset screen arrives as output.
    pub fn reset_screen(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ResetScreen { session });
        async move { reply.await.map(|_| ()) }
    }

    pub fn close_session(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        self.routes.remove_session(session);
        let reply = self.request(RequestBody::CloseSession { session });
        async move { reply.await.map(|_| ()) }
    }

    /// The helper's requests only a window answers, from now on, each to be
    /// answered once with `answer_window_request`.
    pub async fn answer_window_requests(
        &self,
    ) -> Result<mpsc::UnboundedReceiver<WindowRequest>, ClientError> {
        let (sender, requests) = mpsc::unbounded_channel();
        *self.routes.window_requests() = Some(sender);
        self.request(RequestBody::AnswerWindowRequests).await?;
        Ok(requests)
    }

    /// What the git watch finds, from now on, starting with what came while
    /// no one listened; a later call takes them over.
    pub fn git_state_events(&self) -> mpsc::UnboundedReceiver<GitStateEvent> {
        let (sender, events) = mpsc::unbounded_channel();
        let mut route = self.routes.git_state();
        for event in std::mem::take(&mut route.early) {
            let _nobody_listens = sender.send(event);
        }
        route.events = Some(sender);
        events
    }

    /// What reports naming only a directory leave on watched worktrees, from
    /// now on; a later call takes them over.
    pub fn worktree_state_events(&self) -> mpsc::UnboundedReceiver<WorktreeStateEvent> {
        let (sender, events) = mpsc::unbounded_channel();
        let mut route = self.routes.worktree_states();
        for (worktree, (state, detail)) in &route.standing {
            let _nobody_listens = sender.send(WorktreeStateEvent::Changed {
                worktree: worktree.clone(),
                state: Some(*state),
                detail: detail.clone(),
            });
        }
        route.events = Some(sender);
        events
    }

    /// Handled as a hook's report over the helper's socket is.
    pub fn report(
        &self,
        report: SessionStateReport,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::Report(Box::new(report)));
        async move { reply.await.map(|_| ()) }
    }

    /// Replaces what the git watch covers; sent as it is called.
    pub fn watch_git(&self, order: GitWatchOrder) {
        drop(self.request(RequestBody::WatchGit(order)));
    }

    /// A watched worktree's status now, past the pace; `None` where it is not
    /// watched or git could not answer.
    pub async fn read_status(
        &self,
        worktree: PathBuf,
    ) -> Result<Option<WorktreeStatus>, ClientError> {
        match self.request(RequestBody::ReadStatus { worktree }).await? {
            ReplyBody::Status(status) => Ok(status),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// A watched project's branches and merges read again, their events sent
    /// before this answers; nothing where it is not watched.
    pub async fn read_branches(&self, project: PathBuf) -> Result<(), ClientError> {
        match self.request(RequestBody::ReadBranches { project }).await? {
            ReplyBody::Done => Ok(()),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// The project's file as its host's disk has it now, confined there.
    pub async fn read_shared_settings(
        &self,
        project: PathBuf,
    ) -> Result<SharedSettingsReading, ClientError> {
        match self
            .request(RequestBody::ReadSharedSettings { project })
            .await?
        {
            ReplyBody::SharedSettings(reading) => Ok(reading),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// The project's file replaced whole, and as its host then reads it.
    pub async fn write_shared_settings(
        &self,
        project: PathBuf,
        text: String,
    ) -> Result<SharedSettingsReading, ClientError> {
        match self
            .request(RequestBody::WriteSharedSettings { project, text })
            .await?
        {
            ReplyBody::SharedSettings(reading) => Ok(reading),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// A file called `name` in the host's drops directory, where it was put.
    pub async fn write_note(&self, name: String, text: String) -> Result<PathBuf, ClientError> {
        match self.request(RequestBody::WriteNote { name, text }).await? {
            ReplyBody::NoteWritten { file } => Ok(file),
            _ => Err(ClientError::UnexpectedReply),
        }
    }

    /// Resolves once the host's login shell has answered afresh, for what it
    /// has installed to be looked for again.
    pub fn ask_login_shell_again(&self) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::AskLoginShellAgain);
        async move {
            match reply.await? {
                ReplyBody::Done => Ok(()),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// On the PATH the login shell last gave, asked the first time.
    pub fn find_agents(&self) -> impl Future<Output = Result<HostAgents, ClientError>> + use<> {
        let reply = self.request(RequestBody::FindAgents);
        async move {
            match reply.await? {
                ReplyBody::Agents(agents) => Ok(agents),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Catalogue editor ids whose command is on the host's login PATH.
    pub fn find_editors(&self) -> impl Future<Output = Result<Vec<String>, ClientError>> + use<> {
        let reply = self.request(RequestBody::FindEditors);
        async move {
            match reply.await? {
                ReplyBody::Editors(ids) => Ok(ids),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Resolves as the editor's command ends, which may be as the editor closes.
    pub fn run_editor(
        &self,
        run: EditorRun,
    ) -> impl Future<Output = Result<Result<(), EditorRunFailure>, ClientError>> + use<> {
        let reply = self.request(RequestBody::RunEditor(run));
        async move {
            match reply.await? {
                ReplyBody::EditorRan(ended) => Ok(ended),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// What new tabs there can run.
    pub fn find_shells(&self) -> impl Future<Output = Result<HostShells, ClientError>> + use<> {
        let reply = self.request(RequestBody::FindShells);
        async move {
            match reply.await? {
                ReplyBody::Shells(shells) => Ok(shells),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// The debug tools went off: the daemon records for this app no more.
    pub fn end_debug_counts(&self) {
        drop(self.request(RequestBody::EndDebugCounts));
    }

    /// For the debug tools, once a second while they are on.
    pub fn read_debug_counts(
        &self,
    ) -> impl Future<Output = Result<DebugCounts, ClientError>> + use<> {
        let reply = self.request(RequestBody::ReadDebugCounts);
        async move {
            match reply.await? {
                ReplyBody::DebugCounts(counts) => Ok(counts),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Sent as it is called, so before any request made after it.
    pub fn stand_in_services(
        &self,
        stand_in: Option<ServiceStandIn>,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::StandInServices(stand_in.map(Box::new)));
        async move { reply.await.map(|_| ()) }
    }

    /// Each tool asked of its service, so for a page opening and never a poll.
    pub fn read_service_tools(
        &self,
    ) -> impl Future<Output = Result<Vec<(ServiceIntegration, ServiceToolStatus)>, ClientError>> + use<>
    {
        let reply = self.request(RequestBody::ReadServiceTools);
        async move {
            match reply.await? {
                ReplyBody::ServiceTools(tools) => Ok(tools),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// The address of `page` for the checkout at `folder`, as the host's tool
    /// finds it.
    pub fn find_web_page(
        &self,
        folder: PathBuf,
        page: ServiceWebPage,
    ) -> impl Future<Output = Result<Result<String, ServiceReadFailure>, ClientError>> + use<> {
        let reply = self.request(RequestBody::FindWebPage { folder, page });
        async move {
            match reply.await? {
                ReplyBody::WebPage(found) => Ok(found),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    pub fn read_merge_options(
        &self,
        project: PathBuf,
        page: String,
        number: u64,
    ) -> impl Future<Output = Result<Result<MergeOptions, ServiceReadFailure>, ClientError>> + use<>
    {
        let reply = self.request(RequestBody::ReadMergeOptions {
            project,
            page,
            number,
        });
        async move {
            match reply.await? {
                ReplyBody::MergeOptions(options) => Ok(options),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// The parts asked for of what its page lists, each with its answer or why not.
    pub fn read_pull_request_page(
        &self,
        worktree: PathBuf,
        pull_request: PullRequest,
        parts: PullRequestPageParts,
    ) -> impl Future<Output = Result<PullRequestPageReading, ClientError>> + use<> {
        let reply = self.request(RequestBody::ReadPullRequestPage {
            worktree,
            pull_request: Box::new(pull_request),
            parts,
        });
        async move {
            match reply.await? {
                ReplyBody::PullRequestPage(reading)
                    if reading.checks.is_some() == parts.checks
                        && reading.threads.is_some() == parts.threads =>
                {
                    Ok(*reading)
                }
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// One log for each of `checks`, in their order.
    pub fn read_check_logs(
        &self,
        worktree: PathBuf,
        page: String,
        checks: Vec<PullRequestCheck>,
    ) -> impl Future<Output = Result<Vec<CheckLog>, ClientError>> + use<> {
        let asked = checks.len();
        let reply = self.request(RequestBody::ReadCheckLogs {
            worktree,
            page,
            checks,
        });
        async move {
            match reply.await? {
                ReplyBody::CheckLogs(logs) if logs.len() == asked => Ok(logs),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Goes on there if the connection is lost, so an error is no refusal.
    pub fn write_to_pull_request(
        &self,
        project: PathBuf,
        page: String,
        write: PullRequestWrite,
    ) -> impl Future<Output = Result<PullRequestWriteEnd, ClientError>> + use<> {
        let reply = self.request(RequestBody::WriteToPullRequest {
            project,
            page,
            write,
        });
        async move {
            match reply.await? {
                ReplyBody::PullRequestWriteEnded(end) => Ok(end),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Each agent's hook file on the host, read in its login shell's environment.
    pub fn read_agent_hooks(
        &self,
    ) -> impl Future<Output = Result<Vec<AgentHookFile>, ClientError>> + use<> {
        agent_hook_files(self.request(RequestBody::ReadAgentHooks))
    }

    /// Every agent's file as the change left it; a refusal comes as
    /// `RequestFailure::AgentHooks`.
    pub fn change_agent_hooks(
        &self,
        agent: String,
        change: AgentHookChange,
    ) -> impl Future<Output = Result<Vec<AgentHookFile>, ClientError>> + use<> {
        agent_hook_files(self.request(RequestBody::ChangeAgentHooks { agent, change }))
    }

    /// Fails `Stopped` where `stop_operation(operation)` came first.
    pub fn auto_rename(
        &self,
        operation: Uuid,
        run: RenameRun,
    ) -> impl Future<Output = Result<RenameOutcome, ClientError>> + use<> {
        let reply = self.request(RequestBody::AutoRename { operation, run });
        async move {
            match reply.await? {
                ReplyBody::Renamed(outcome) => Ok(outcome),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// What the Files panel lists of `worktree`.
    pub fn list_files(
        &self,
        worktree: PathBuf,
        order: FileListingOrder,
    ) -> impl Future<Output = Result<FileListing, ClientError>> + use<> {
        let reply = self.request(RequestBody::ListFiles { worktree, order });
        async move {
            match reply.await? {
                ReplyBody::Files(listing) => Ok(*listing),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// One level of a folder git ignores whole, `folder` relative to `worktree`.
    pub fn read_folder(
        &self,
        worktree: PathBuf,
        folder: String,
    ) -> impl Future<Output = Result<Vec<FolderEntry>, ClientError>> + use<> {
        let reply = self.request(RequestBody::ReadFolder { worktree, folder });
        async move {
            match reply.await? {
                ReplyBody::FolderEntries(entries) => Ok(entries),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Fails `Stopped` where `stop_operation(operation)` came first; git's
    /// own refusal is an answer.
    pub fn search_text(
        &self,
        operation: Uuid,
        worktree: PathBuf,
        query: TextSearchQuery,
    ) -> impl Future<Output = Result<Result<TextSearchResults, TextSearchFailure>, ClientError>> + use<>
    {
        let reply = self.request(RequestBody::SearchText {
            operation,
            worktree,
            query,
        });
        async move {
            match reply.await? {
                ReplyBody::TextFound(found) => Ok(found),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// What a click on a worktree's file opens it as.
    pub fn open_file(
        &self,
        worktree: PathBuf,
        path: String,
    ) -> impl Future<Output = Result<FileOpening, ClientError>> + use<> {
        let reply = self.request(RequestBody::OpenFile { worktree, path });
        async move {
            match reply.await? {
                ReplyBody::FileOpening(opening) => Ok(opening),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// What a path or `file:` URL clicked in a pane opens.
    pub fn open_link(
        &self,
        directory: PathBuf,
        link: String,
    ) -> impl Future<Output = Result<LinkOpening, ClientError>> + use<> {
        let reply = self.request(RequestBody::OpenLink { directory, link });
        async move {
            match reply.await? {
                ReplyBody::LinkOpening(opening) => Ok(opening),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// A file tab's file against its committed side.
    pub fn read_file(
        &self,
        worktree: PathBuf,
        path: String,
        order: FileReadOrder,
    ) -> impl Future<Output = Result<FileRead, ClientError>> + use<> {
        let reply = self.request(RequestBody::ReadFile {
            worktree,
            path,
            order,
        });
        async move {
            match reply.await? {
                ReplyBody::FileRead(read) => Ok(*read),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Whether a file tab's file is gone from disk, as its read would say.
    pub fn is_file_gone(
        &self,
        worktree: PathBuf,
        path: String,
    ) -> impl Future<Output = Result<bool, ClientError>> + use<> {
        let reply = self.request(RequestBody::IsFileGone { worktree, path });
        async move {
            match reply.await? {
                ReplyBody::IsFileGone(is_gone) => Ok(is_gone),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// An image a file's rendered page draws, `None` for one it may not.
    pub fn read_page_image(
        &self,
        worktree: PathBuf,
        path: String,
    ) -> impl Future<Output = Result<Option<ImageBytes>, ClientError>> + use<> {
        let reply = self.request(RequestBody::ReadPageImage { worktree, path });
        async move {
            match reply.await? {
                ReplyBody::PageImage(image) => Ok(image),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
    }

    /// Sent as it is called; the helper may have gone, which is no failure.
    pub fn answer_window_request(&self, ask: WindowAsk, reply: ControlReply) {
        self.routes.withdrawals().remove(&ask);
        drop(self.request(RequestBody::WindowReply { ask, reply }));
    }

    /// Stops the daemon's socket and hangs up its sessions, returning once
    /// they are gone, so a quitting app leaves no socket or startup files.
    pub fn shut_down(&self) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ShutDown);
        async move { reply.await.map(|_| ()) }
    }

    pub fn is_closed(&self) -> bool {
        *self.routes.is_closed.borrow()
    }

    /// Resolves once the connection has ended, at once where it already has.
    pub fn closed(&self) -> impl Future<Output = ()> + use<> {
        let mut is_closed = self.routes.is_closed.subscribe();
        async move {
            let _sender_gone = is_closed.wait_for(|closed| *closed).await;
        }
    }

    /// Sends now and returns the wait for the reply.
    fn request(
        &self,
        body: RequestBody,
    ) -> impl Future<Output = Result<ReplyBody, ClientError>> + use<> {
        let id = RequestId(self.next_request.fetch_add(1, Ordering::Relaxed));
        let (reply, answered) = oneshot::channel();
        self.routes.wait_for_reply(id, reply);
        let sent = self
            .outgoing
            .send(Frame::Request(RequestMessage { id, body }))
            .map_err(|_| ClientError::Disconnected);
        async move {
            sent?;
            Ok(answered.await.map_err(|_| ClientError::Disconnected)??)
        }
    }
}

async fn agent_hook_files(
    reply: impl Future<Output = Result<ReplyBody, ClientError>>,
) -> Result<Vec<AgentHookFile>, ClientError> {
    match reply.await? {
        ReplyBody::AgentHooks(files) => Ok(files),
        _ => Err(ClientError::UnexpectedReply),
    }
}

impl Routes {
    fn replies(&self) -> std::sync::MutexGuard<'_, PendingReplies> {
        self.replies.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Once disconnected the sender is dropped, so the wait fails at once.
    fn wait_for_reply(&self, id: RequestId, reply: ReplySender) {
        let mut replies = self.replies();
        if !replies.is_disconnected {
            replies.waiting.insert(id, reply);
        }
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, SessionStreams> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remove_session(&self, session: SessionId) {
        if let Some(route) = self.sessions().remove(&session) {
            route.let_go();
        }
    }

    fn window_requests(
        &self,
    ) -> std::sync::MutexGuard<'_, Option<mpsc::UnboundedSender<WindowRequest>>> {
        self.window_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn withdrawals(&self) -> std::sync::MutexGuard<'_, HashMap<WindowAsk, watch::Sender<bool>>> {
        self.withdrawals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn git_state(&self) -> std::sync::MutexGuard<'_, GitStateRoute> {
        self.git_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn worktree_states(&self) -> std::sync::MutexGuard<'_, WorktreeStateRoute> {
        self.worktree_states
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn send_worktree_state(&self, event: WorktreeStateEvent) {
        let mut route = self.worktree_states();
        if let WorktreeStateEvent::Changed {
            worktree,
            state,
            detail,
        } = &event
        {
            match state {
                Some(state) => route
                    .standing
                    .insert(worktree.clone(), (*state, detail.clone())),
                None => route.standing.remove(worktree),
            };
        }
        if let Some(events) = &route.events {
            let _nobody_listens = events.send(event);
        }
    }

    async fn deliver(&self, frame: Frame) {
        let (session, update) = match frame {
            Frame::Reply(reply) => {
                if let Some(waiting) = self.replies().waiting.remove(&reply.id) {
                    let _asker_gone = waiting.send(reply.result);
                }
                return;
            }
            Frame::Snapshot { session, bytes } => (
                session,
                SessionUpdate::Snapshot(terminal_snapshot::expanded(bytes).await),
            ),
            Frame::Output { session, bytes } => (session, SessionUpdate::Output(bytes)),
            Frame::Event(Event::SessionExited { session, exit }) => {
                (session, SessionUpdate::Exited(exit))
            }
            Frame::Event(Event::SessionChanged { session, summary }) => {
                (session, SessionUpdate::Changed(summary))
            }
            Frame::Event(Event::SessionNews { session, news }) => {
                (session, SessionUpdate::News(news))
            }
            Frame::Event(Event::AgentDirectoryMoved { session, directory }) => {
                (session, SessionUpdate::AgentDirectoryMoved(directory))
            }
            Frame::Event(Event::ClipboardRequested { session, request }) => {
                (session, SessionUpdate::ClipboardRequested(request))
            }
            Frame::Event(Event::PasswordPrompt { session, is_up }) => {
                (session, SessionUpdate::PasswordPrompt(is_up))
            }
            Frame::Event(Event::WorktreeChanged {
                worktree,
                state,
                detail,
            }) => {
                self.send_worktree_state(WorktreeStateEvent::Changed {
                    worktree,
                    state,
                    detail,
                });
                return;
            }
            Frame::Event(Event::WorktreeNews { worktree, news }) => {
                self.send_worktree_state(WorktreeStateEvent::News { worktree, news });
                return;
            }
            Frame::Event(Event::WindowRequest { ask, request }) => {
                if let Some(requests) = &*self.window_requests() {
                    let (withdrawal, is_withdrawn) = watch::channel(false);
                    self.withdrawals().insert(ask, withdrawal);
                    let _nobody_answers = requests.send(WindowRequest {
                        ask,
                        request,
                        is_withdrawn,
                    });
                }
                return;
            }
            Frame::Event(Event::WindowRequestWithdrawn { ask }) => {
                if let Some(withdrawal) = self.withdrawals().remove(&ask) {
                    withdrawal.send_replace(true);
                }
                return;
            }
            Frame::Event(Event::GitState(event)) => {
                let mut route = self.git_state();
                match &route.events {
                    Some(events) => {
                        let _nobody_listens = events.send(event);
                    }
                    None if route.early.len() < EARLY_GIT_EVENTS => route.early.push(event),
                    None => {}
                }
                return;
            }
            Frame::Hello(_) | Frame::Request(_) | Frame::Input { .. } => return,
        };
        let is_last = matches!(update, SessionUpdate::Exited(_));
        // Kept routed while the exit waits for room, so a close can still let it go.
        let Some(route) = self.sessions().get(&session).cloned() else {
            return;
        };
        let ends_route = tokio::select! {
            sent = route.updates.send(update) => is_last || sent.is_err(),
            () = route.let_go.notified() => false,
        };
        if ends_route {
            let mut sessions = self.sessions();
            if sessions
                .get(&session)
                .is_some_and(|current| Arc::ptr_eq(&current.let_go, &route.let_go))
            {
                sessions.remove(&session);
            }
        }
    }

    /// A request that would not encode fails alone; the connection stays.
    fn fail(&self, frame: &Frame, error: &serde_json::Error) {
        if let Frame::Request(request) = frame
            && let Some(waiting) = self.replies().waiting.remove(&request.id)
        {
            let _asker_gone = waiting.send(Err(RequestFailure::Unencodable(error.to_string())));
        }
    }

    /// Every wait for a reply ends, and every session's updates with it.
    /// Closed first, so a request failing from here reads as a disconnection.
    fn disconnect(&self) {
        self.is_closed.send_replace(true);
        let mut replies = self.replies();
        replies.waiting.clear();
        replies.is_disconnected = true;
        drop(replies);
        for (_, route) in self.sessions().drain() {
            route.let_go();
        }
        *self.window_requests() = None;
        self.withdrawals().clear();
        *self.git_state() = GitStateRoute::default();
        *self.worktree_states() = WorktreeStateRoute::default();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(5);

    /// A client, and the daemon's end of its stream for the test to speak.
    async fn connected_to_fake_daemon(buffer: usize) -> (Client, tokio::io::DuplexStream) {
        let (client_end, mut daemon_end) = tokio::io::duplex(buffer);
        let connecting = tokio::spawn(Client::connect(client_end));
        read_frame(&mut daemon_end).await.unwrap();
        write_frame(&mut daemon_end, &Frame::Hello(Hello::ours()))
            .await
            .unwrap();
        (connecting.await.unwrap().unwrap(), daemon_end)
    }

    /// The next request the client sent, skipping its input.
    async fn next_request(daemon_end: &mut tokio::io::DuplexStream) -> RequestMessage {
        loop {
            if let Some(Frame::Request(request)) = read_frame(daemon_end).await.unwrap() {
                return request;
            }
        }
    }

    async fn reply(daemon_end: &mut tokio::io::DuplexStream, id: RequestId, body: ReplyBody) {
        let reply = Frame::Reply(crate::protocol::ReplyMessage {
            id,
            result: Ok(body),
        });
        write_frame(daemon_end, &reply).await.unwrap();
    }

    #[tokio::test]
    async fn closing_a_session_whose_unread_updates_fill_their_channel_still_gets_its_reply() {
        let (client, mut daemon_end) = connected_to_fake_daemon(4 * 1024 * 1024).await;
        let session = SessionId(7);
        let attaching = tokio::spawn({
            let client = client.clone();
            async move { client.attach(session).await }
        });
        let attach = next_request(&mut daemon_end).await;
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        reply(&mut daemon_end, attach.id, ReplyBody::Attached { size }).await;
        let unread = attaching.await.unwrap().unwrap();
        for _ in 0..SESSION_UPDATES * 2 {
            let output = Frame::Output {
                session,
                bytes: b"x".to_vec(),
            };
            write_frame(&mut daemon_end, &output).await.unwrap();
        }
        while unread.updates.capacity() > 0 {
            tokio::task::yield_now().await;
        }
        // The reader goes on to the next update and waits for room for it.
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }

        let closing = client.close_session(session);
        let close = next_request(&mut daemon_end).await;
        reply(&mut daemon_end, close.id, ReplyBody::Done).await;

        let closed = tokio::time::timeout(PATIENCE, closing).await;
        assert!(matches!(closed, Ok(Ok(()))), "{closed:?}");
    }

    #[tokio::test]
    async fn closing_a_session_whose_exit_waits_on_its_full_unread_channel_still_gets_its_reply() {
        let (client, mut daemon_end) = connected_to_fake_daemon(4 * 1024 * 1024).await;
        let session = SessionId(7);
        let attaching = tokio::spawn({
            let client = client.clone();
            async move { client.attach(session).await }
        });
        let attach = next_request(&mut daemon_end).await;
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        reply(&mut daemon_end, attach.id, ReplyBody::Attached { size }).await;
        let unread = attaching.await.unwrap().unwrap();
        for _ in 0..SESSION_UPDATES {
            let output = Frame::Output {
                session,
                bytes: b"x".to_vec(),
            };
            write_frame(&mut daemon_end, &output).await.unwrap();
        }
        let exited = Frame::Event(Event::SessionExited {
            session,
            exit: crate::protocol::SessionExit::Code(0),
        });
        write_frame(&mut daemon_end, &exited).await.unwrap();
        while unread.updates.capacity() > 0 {
            tokio::task::yield_now().await;
        }
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }

        let closing = client.close_session(session);
        let close = next_request(&mut daemon_end).await;
        reply(&mut daemon_end, close.id, ReplyBody::Done).await;

        let closed = tokio::time::timeout(PATIENCE, closing).await;
        assert!(matches!(closed, Ok(Ok(()))), "{closed:?}");
    }

    #[tokio::test]
    async fn a_request_that_cannot_be_written_fails_and_the_connection_reads_as_closed() {
        let (from_daemon, mut daemon_writes) = tokio::io::duplex(4096);
        let (to_daemon, mut daemon_reads) = tokio::io::duplex(4096);
        let connecting = tokio::spawn(Client::connect(tokio::io::join(from_daemon, to_daemon)));
        read_frame(&mut daemon_reads).await.unwrap();
        write_frame(&mut daemon_writes, &Frame::Hello(Hello::ours()))
            .await
            .unwrap();
        let client = connecting.await.unwrap().unwrap();

        drop(daemon_reads);
        let attached = tokio::time::timeout(PATIENCE, client.attach(SessionId(1))).await;

        assert!(
            matches!(attached, Ok(Err(ClientError::Disconnected))),
            "{:?}",
            attached.map(|it| it.err())
        );
        assert!(client.is_closed());
    }

    #[tokio::test]
    async fn git_state_sent_before_anyone_listens_waits_for_the_first_listener() {
        let (client, mut daemon_end) = connected_to_fake_daemon(4096).await;
        let event = GitStateEvent::ProjectPresence {
            project: PathBuf::from("/repo"),
            is_missing: true,
        };
        let asking = client.set_seen_worktree(None);
        let request = next_request(&mut daemon_end).await;
        write_frame(
            &mut daemon_end,
            &Frame::Event(Event::GitState(event.clone())),
        )
        .await
        .unwrap();
        reply(&mut daemon_end, request.id, ReplyBody::Done).await;
        asking.await.unwrap();

        let mut events = client.git_state_events();

        assert_eq!(events.try_recv().ok(), Some(event));
    }

    #[tokio::test]
    async fn a_request_made_after_the_daemon_hung_up_fails_rather_than_waiting_forever() {
        let (client_end, mut daemon_end) = tokio::io::duplex(4096);
        let connecting = tokio::spawn(Client::connect(client_end));
        read_frame(&mut daemon_end).await.unwrap();
        write_frame(&mut daemon_end, &Frame::Hello(Hello::ours()))
            .await
            .unwrap();
        let client = connecting.await.unwrap().unwrap();
        let first = client.close_session(SessionId(1));
        read_frame(&mut daemon_end).await.unwrap();
        drop(daemon_end);
        assert!(matches!(first.await, Err(ClientError::Disconnected)));
        let second =
            tokio::time::timeout(Duration::from_secs(5), client.close_session(SessionId(2))).await;
        assert!(
            matches!(second, Ok(Err(ClientError::Disconnected))),
            "{second:?}"
        );
    }

    #[tokio::test]
    async fn a_client_hears_when_the_daemon_hangs_up_and_after_it_has() {
        let (client_end, mut daemon_end) = tokio::io::duplex(4096);
        let connecting = tokio::spawn(Client::connect(client_end));
        read_frame(&mut daemon_end).await.unwrap();
        write_frame(&mut daemon_end, &Frame::Hello(Hello::ours()))
            .await
            .unwrap();
        let client = connecting.await.unwrap().unwrap();
        let closing = client.closed();

        drop(daemon_end);

        let heard = tokio::time::timeout(Duration::from_secs(5), closing).await;
        assert!(heard.is_ok());
        let again = tokio::time::timeout(Duration::from_secs(5), client.closed()).await;
        assert!(again.is_ok());
        assert!(client.is_closed());
    }
}
