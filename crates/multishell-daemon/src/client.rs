//! The app's side of a connection to one host's daemon.

#[cfg(test)]
mod fake_daemon;
mod reply;
mod routes;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use multishell_core::shared::system_words::system_words;
use multishell_core::shared::terminal::{SessionColors, TerminalRules, TerminalSize};
use multishell_git::{
    ChangesPastHead, FileListing, FileListingOrder, FolderContents, FolderKind, ListedWorktree,
    NewWorktreeBranches, TextSearchAnswer, TextSearchQuery, UnfinishedUpdate, WorktreeStatus,
};
use multishell_subprocess::program_exit::ProgramExit;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

pub use reply::Reply;
use routes::{Routes, SearchedFiles, SessionRoute};

use crate::agent_detection::HostAgents;
use crate::agent_hooks::{AgentHookChange, AgentHookFile};
use crate::auto_rename::{RenameOutcome, RenameRun};
use crate::control::{ControlReply, ControlRequest, SessionStateReport};
use crate::debug_counts::DebugCounts;
use crate::editor_launch::{EditorRun, EditorRunFailure};
use crate::file_reading::{
    DrawnImages, FileOpening, FileRead, FileReadOrder, ImageBytes, LinkOpening,
};
use crate::git_watch::{GitStateEvent, GitWatchOrder, SharedSettingsReading};
use crate::protocol::requests::{
    AddWorktree, AskLoginShellAgain, Attach, AutoRename, ChangeAgentHooks, FetchBase, FetchProject,
    FindAgents, FindEditors, FindShells, HasChangesPastHead, HasFolder, Instruction, IsFileGone,
    JudgeRemoval, ListFiles, ListWorktrees, OpenFile, OpenLink, PlaceFiles, ReadAgentHooks,
    ReadBlockingBranch, ReadBranches, ReadDebugCounts, ReadFile, ReadFolder, ReadFolderKind,
    ReadNewWorktreeBranches, ReadPageImage, ReadRemovalFacts, ReadSharedSettings, ReadStatus,
    ReadUnfinishedUpdate, ReadUpdateConflicts, Request, RunHook, SearchText, WriteNote,
    WriteSharedSettings,
};
use crate::protocol::{
    ClipboardRequest, Frame, FrameError, HandshakeError, Hello, RequestFailure, RequestId,
    RequestMessage, SessionId, SessionLaunch, SessionState, SessionSummary, StateDetail, StateNews,
    WindowAsk, read_frame, read_hello, write_frame,
};
use crate::repository_facts::{RepositoryFacts, RepositoryQuestion};
use crate::shell_detection::HostShells;
use crate::worktrees::{
    BaseUpdate, BaseUpdateCheck, BaseUpdateOutcome, BaseUpdateRefusal, BranchOutcome, BranchPush,
    BranchPushCheck, BranchPushRefusal, BranchRemoval, CheckedBaseUpdate, CheckedBranchPush,
    FilePlacementOrder, FoundAtPath, HookRun, RemovalFacts, UpdateAbort, UpdateAbortOutcome,
    UpdateConflicts, WorktreeAddition, WorktreeRemoval,
};

/// Updates buffered for one session before the connection waits for the app, as few as the
/// daemon's queue holds and for its reason.
const SESSION_UPDATES: usize = 8;
/// A paste goes in frames of at most this, well inside the frame limit.
const INPUT_CHUNK: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("the daemon could not start: {}", system_words(.0))]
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
    /// `None` where the host cannot tell how it ended.
    Exited(Option<ProgramExit>),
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
        let hello = read_hello(&mut reader).await??;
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
        // Weak, or the connection would outlive the last of its clients.
        let answers = outgoing.downgrade();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_frame(&mut reader).await {
                if frame == Frame::Ping {
                    if let Some(answers) = answers.upgrade() {
                        let _hanging_up = answers.send(Frame::Pong);
                    }
                } else {
                    reading_routes.deliver(frame).await;
                }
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

    /// As a host's daemon is, whose home is another than this machine's.
    #[cfg(feature = "test-support")]
    pub fn with_home_for_test(self, home: &str) -> Client {
        Client {
            home: Some(Arc::from(Path::new(home))),
            ..self
        }
    }

    /// As one whose connection has dropped, with no daemon ever behind it.
    #[cfg(feature = "test-support")]
    pub fn disconnected_for_test() -> Client {
        let (outgoing, _) = mpsc::unbounded_channel();
        let routes = Arc::new(Routes::default());
        routes.disconnect();
        Client {
            outgoing,
            routes,
            next_request: Arc::new(AtomicU64::new(1)),
            home: None,
        }
    }

    pub fn open_session(&self, launch: SessionLaunch) -> Reply<SessionId> {
        self.request(launch)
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
        match self.request(Attach { session }).await {
            Ok(size) => Ok(Attachment { size, updates }),
            Err(failure) => {
                self.routes.remove_session(session);
                Err(failure)
            }
        }
    }

    /// What `directory` on this host is to git.
    pub fn folder_kind(&self, directory: PathBuf) -> Reply<FolderKind> {
        self.request(ReadFolderKind { directory })
    }

    /// Whether anything is at `folder` on this host, one it may not read included.
    pub fn has_folder(&self, folder: PathBuf) -> Reply<bool> {
        self.request(HasFolder { folder })
    }

    /// The project's worktrees as git lists them, refused where git's answer
    /// could drop every tab: empty, or another repository's.
    pub fn list_worktrees(&self, project: PathBuf) -> Reply<Vec<ListedWorktree>> {
        self.request(ListWorktrees { project })
    }

    /// `operation` names the add, so `stop_operation` can end it.
    pub fn add_worktree(&self, operation: Uuid, addition: WorktreeAddition) -> Reply<()> {
        self.request(AddWorktree {
            operation,
            addition,
        })
    }

    /// The project's default remote fetched, `RequestFailure::RemoteTimedOut`
    /// where it never answered.
    pub fn fetch(&self, project: PathBuf) -> Reply<()> {
        self.request(FetchProject { project })
    }

    pub fn check_branch_push(
        &self,
        check: BranchPushCheck,
    ) -> Reply<Result<CheckedBranchPush, BranchPushRefusal>> {
        self.request(check)
    }

    /// `RequestFailure::RemoteTimedOut` where it never answered.
    pub fn push_branch(&self, push: BranchPush) -> Reply<()> {
        self.request(push)
    }

    pub fn new_worktree_branches(
        &self,
        project: PathBuf,
        default_branch_override: Option<String>,
    ) -> Reply<NewWorktreeBranches> {
        self.request(ReadNewWorktreeBranches {
            project,
            default_branch_override,
        })
    }

    pub fn blocking_branch(&self, project: PathBuf, branch: String) -> Reply<Option<String>> {
        self.request(ReadBlockingBranch { project, branch })
    }

    /// Asked before an update's question and again after its fetch.
    pub fn check_base_update(
        &self,
        asked: BaseUpdateCheck,
    ) -> Reply<Result<CheckedBaseUpdate, BaseUpdateRefusal>> {
        self.request(asked)
    }

    /// `RequestFailure::BaseRemoteMissing` where no remote holds it any more.
    pub fn fetch_base(&self, worktree: PathBuf, base_ref: String) -> Reply<()> {
        self.request(FetchBase { worktree, base_ref })
    }

    /// `RequestFailure::IndexLocked` where another git held the index.
    pub fn update_from_base(&self, update: BaseUpdate) -> Reply<BaseUpdateOutcome> {
        self.request(update)
    }

    /// Leaves its conflicts out, so it can be aborted where git cannot list them.
    pub fn read_unfinished_update(&self, worktree: PathBuf) -> Reply<Option<UnfinishedUpdate>> {
        self.request(ReadUnfinishedUpdate { worktree })
    }

    /// Asked before the conflicts are handed to an agent.
    pub fn read_update_conflicts(&self, worktree: PathBuf) -> Reply<Option<UpdateConflicts>> {
        self.request(ReadUpdateConflicts { worktree })
    }

    /// `RequestFailure::IndexLocked` where another git held the index.
    pub fn abort_update(&self, abort: UpdateAbort) -> Reply<UpdateAbortOutcome> {
        self.request(abort)
    }

    pub fn removal_facts(&self, folder: PathBuf, is_detached: bool) -> Reply<RemovalFacts> {
        self.request(ReadRemovalFacts {
            folder,
            is_detached,
        })
    }

    /// Asked before the pre-delete hook runs; `RequestFailure::NotRemoved` where
    /// the removal would be refused.
    pub fn judge_removal(&self, project: PathBuf, folder: PathBuf) -> Reply<FoundAtPath> {
        self.request(JudgeRemoval { project, folder })
    }

    /// What it found at the path as it went.
    pub fn remove_worktree(&self, removal: WorktreeRemoval) -> Reply<FoundAtPath> {
        self.request(removal)
    }

    pub fn remove_branch(&self, removal: BranchRemoval) -> Reply<BranchOutcome> {
        self.request(removal)
    }

    /// `operation` names the run, so `stop_operation` can end it.
    pub fn run_hook(&self, operation: Uuid, run: HookRun) -> Reply<()> {
        self.request(RunHook { operation, run })
    }

    /// `operation` names the list's run, so `stop_operation` can end it.
    /// Returns the entries skipped for naming somewhere else.
    pub fn place_files(&self, operation: Uuid, placing: FilePlacementOrder) -> Reply<Vec<String>> {
        self.request(PlaceFiles { operation, placing })
    }

    pub fn stop_operation(&self, operation: Uuid) -> Reply<()> {
        self.request(Instruction::StopOperation { operation })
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
    pub fn resize(&self, session: SessionId, size: TerminalSize) -> Reply<()> {
        self.request(Instruction::Resize { session, size })
    }

    /// Whether the session is in the pane with the keyboard of a window being
    /// looked at, which clears a Done and keeps a new one from landing.
    pub fn set_seen(&self, session: SessionId, is_seen: bool) -> Reply<()> {
        self.request(Instruction::SetSeen { session, is_seen })
    }

    /// Whether the session's pane is on screen, for a program that asked to be
    /// told as it is hidden and shown.
    pub fn set_visible(&self, session: SessionId, is_visible: bool) -> Reply<()> {
        self.request(Instruction::SetVisible {
            session,
            is_visible,
        })
    }

    /// The worktree shown in a window being looked at, which clears its own
    /// Done and keeps a new one from landing; `None` where none is.
    pub fn set_seen_worktree(&self, worktree: Option<PathBuf>) -> Reply<()> {
        self.request(Instruction::SetSeenWorktree { worktree })
    }

    /// The user's own clear of the dot reports naming only a directory left
    /// on the worktree.
    pub fn clear_worktree_state(&self, worktree: PathBuf) -> Reply<()> {
        self.request(Instruction::ClearWorktreeState { worktree })
    }

    /// The colours the session's pane is now drawn in, for a program that asks.
    pub fn set_colors(&self, session: SessionId, colors: SessionColors) -> Reply<()> {
        self.request(Instruction::SetColors { session, colors })
    }

    /// The user's Ghostty settings were read again.
    pub fn set_rules(&self, session: SessionId, rules: TerminalRules) -> Reply<()> {
        self.request(Instruction::SetRules { session, rules })
    }

    /// The user's own clear of the session's dot.
    pub fn clear_state(&self, session: SessionId) -> Reply<()> {
        self.request(Instruction::ClearState { session })
    }

    /// Ghostty's `clear_screen`; the cleared screen arrives as output.
    pub fn clear_screen(&self, session: SessionId) -> Reply<()> {
        self.request(Instruction::ClearScreen { session })
    }

    /// Ghostty's `reset`; the reset screen arrives as output.
    pub fn reset_screen(&self, session: SessionId) -> Reply<()> {
        self.request(Instruction::ResetScreen { session })
    }

    pub fn close_session(&self, session: SessionId) -> Reply<()> {
        self.routes.remove_session(session);
        self.request(Instruction::CloseSession { session })
    }

    /// Ends whatever session the pane has on this host, by the pane's own id, so a
    /// client that never attached to it can.
    pub fn close_pane(&self, pane: Uuid) -> Reply<()> {
        self.request(Instruction::ClosePane { pane })
    }

    /// Hears no more of the session, which runs on.
    pub fn let_go_of_session(&self, session: SessionId) {
        self.routes.remove_session(session);
    }

    /// The helper's requests only a window answers, from now on, each to be
    /// answered once with `answer_window_request`.
    pub async fn answer_window_requests(
        &self,
    ) -> Result<mpsc::UnboundedReceiver<WindowRequest>, ClientError> {
        let (sender, requests) = mpsc::unbounded_channel();
        *self.routes.window_requests() = Some(sender);
        self.request(Instruction::AnswerWindowRequests).await?;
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
    pub fn report(&self, report: SessionStateReport) -> Reply<()> {
        self.request(Instruction::Report(Box::new(report)))
    }

    /// Replaces what the git watch covers; sent as it is called.
    pub fn watch_git(&self, order: GitWatchOrder) {
        drop(self.request(Instruction::WatchGit(order)));
    }

    /// A watched worktree's status now, past the pace; `None` where it is not
    /// watched or git could not answer.
    pub fn read_status(&self, worktree: PathBuf) -> Reply<Option<WorktreeStatus>> {
        self.request(ReadStatus { worktree })
    }

    /// A watched project's branches and merges read again, their events sent
    /// before this answers; nothing where it is not watched.
    pub fn read_branches(&self, project: PathBuf) -> Reply<()> {
        self.request(ReadBranches { project })
    }

    /// The project's file as its host's disk has it now, confined there.
    pub fn read_shared_settings(&self, project: PathBuf) -> Reply<SharedSettingsReading> {
        self.request(ReadSharedSettings { project })
    }

    /// The project's file replaced whole, and as its host then reads it.
    pub fn write_shared_settings(
        &self,
        project: PathBuf,
        text: String,
    ) -> Reply<SharedSettingsReading> {
        self.request(WriteSharedSettings { project, text })
    }

    /// A file called `name` in the host's drops directory, where it was put.
    pub fn write_note(&self, name: String, text: String) -> Reply<PathBuf> {
        self.request(WriteNote { name, text })
    }

    /// Resolves once the host's login shell has answered afresh, for what it
    /// has installed to be looked for again.
    pub fn ask_login_shell_again(&self) -> Reply<()> {
        self.request(AskLoginShellAgain)
    }

    /// On the PATH the login shell last gave, asked the first time.
    pub fn find_agents(&self) -> Reply<HostAgents> {
        self.request(FindAgents)
    }

    /// Catalogue editor ids whose command is on the host's login PATH.
    pub fn find_editors(&self) -> Reply<Vec<String>> {
        self.request(FindEditors)
    }

    /// Resolves as the editor's command ends, which may be as the editor closes.
    pub fn run_editor(&self, run: EditorRun) -> Reply<Result<(), EditorRunFailure>> {
        self.request(run)
    }

    /// What new tabs there can run.
    pub fn find_shells(&self) -> Reply<HostShells> {
        self.request(FindShells)
    }

    /// The debug tools went off: the daemon records for this app no more.
    pub fn end_debug_counts(&self) {
        drop(self.request(Instruction::EndDebugCounts));
    }

    /// For the debug tools, once a second while they are on.
    pub fn read_debug_counts(&self) -> Reply<DebugCounts> {
        self.request(ReadDebugCounts)
    }

    /// `None` where the folder is not there.
    pub fn read_repository(
        &self,
        question: RepositoryQuestion,
    ) -> Reply<Option<Box<RepositoryFacts>>> {
        self.request(question)
    }

    /// `None` where git could not say.
    pub fn has_changes_past_head(
        &self,
        project: PathBuf,
        asked: ChangesPastHead,
    ) -> Reply<Option<bool>> {
        self.request(HasChangesPastHead { project, asked })
    }

    /// Each agent's hook file on the host, read in its login shell's environment.
    pub fn read_agent_hooks(&self) -> Reply<Vec<AgentHookFile>> {
        self.request(ReadAgentHooks)
    }

    /// Every agent's file as the change left it; a refusal comes as
    /// `RequestFailure::AgentHooks`.
    pub fn change_agent_hooks(
        &self,
        agent: String,
        change: AgentHookChange,
    ) -> Reply<Vec<AgentHookFile>> {
        self.request(ChangeAgentHooks { agent, change })
    }

    /// Fails `Stopped` where `stop_operation(operation)` came first.
    pub fn auto_rename(&self, operation: Uuid, run: RenameRun) -> Reply<RenameOutcome> {
        self.request(AutoRename { operation, run })
    }

    /// What the Files panel lists of `worktree`.
    pub fn list_files(
        &self,
        worktree: PathBuf,
        order: FileListingOrder,
    ) -> impl Future<Output = Result<FileListing, ClientError>> + use<> {
        let listing = self.request(ListFiles { worktree, order });
        async move { listing.await.map(|listing| *listing) }
    }

    /// One level of a folder git ignores whole, `folder` relative to `worktree`.
    pub fn read_folder(&self, worktree: PathBuf, folder: String) -> Reply<FolderContents> {
        self.request(ReadFolder { worktree, folder })
    }

    /// The files as git finds them, ending with the search, and how it ended: `Stopped` where
    /// `stop_operation(operation)` came first; git's own refusal is an answer.
    pub fn search_text(
        &self,
        operation: Uuid,
        worktree: PathBuf,
        query: TextSearchQuery,
    ) -> (
        mpsc::UnboundedReceiver<SearchedFiles>,
        Reply<TextSearchAnswer>,
    ) {
        let id = self.next_request_id();
        let (batches, found) = mpsc::unbounded_channel();
        self.routes.wait_for_text_found(id, batches);
        let search = SearchText {
            operation,
            worktree,
            query,
        };
        (found, self.request_as(id, search))
    }

    /// What a click on a worktree's file opens it as.
    pub fn open_file(&self, worktree: PathBuf, path: String) -> Reply<FileOpening> {
        self.request(OpenFile {
            worktree,
            path,
            drawn: DrawnImages::here(),
        })
    }

    /// What a path or `file:` URL clicked in a pane opens.
    pub fn open_link(&self, directory: PathBuf, link: String) -> Reply<LinkOpening> {
        self.request(OpenLink { directory, link })
    }

    /// A file tab's file against its committed side. `held_object` is git's id for the committed
    /// image the caller holds, which is then not sent again.
    pub fn read_file(
        &self,
        worktree: PathBuf,
        path: String,
        order: FileReadOrder,
        held_object: Option<String>,
    ) -> impl Future<Output = Result<FileRead, ClientError>> + use<> {
        let read = self.request(ReadFile {
            worktree,
            path,
            order,
            drawn: DrawnImages::here(),
            held_object,
        });
        async move { read.await.map(|read| *read) }
    }

    /// Whether a file tab's file is gone from disk, as its read would say.
    pub fn is_file_gone(&self, worktree: PathBuf, path: String) -> Reply<bool> {
        self.request(IsFileGone { worktree, path })
    }

    /// An image a file's rendered page draws, `None` for one it may not.
    pub fn read_page_image(&self, worktree: PathBuf, path: String) -> Reply<Option<ImageBytes>> {
        self.request(ReadPageImage { worktree, path })
    }

    /// Sent as it is called; the helper may have gone, which is no failure.
    pub fn answer_window_request(&self, ask: WindowAsk, reply: ControlReply) {
        self.routes.withdrawals().remove(&ask);
        drop(self.request(Instruction::WindowReply { ask, reply }));
    }

    /// Stops the daemon's socket and hangs up its sessions, returning once
    /// they are gone, so a quitting app leaves no socket or startup files.
    pub fn shut_down(&self) -> Reply<()> {
        self.request(Instruction::ShutDown)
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

    /// Sent as it is called, so requests reach the daemon in the order they were made.
    fn request<R: Request>(&self, request: R) -> Reply<R::Answer> {
        self.request_as(self.next_request_id(), request)
    }

    fn next_request_id(&self) -> RequestId {
        RequestId(self.next_request.fetch_add(1, Ordering::Relaxed))
    }

    fn request_as<R: Request>(&self, id: RequestId, request: R) -> Reply<R::Answer> {
        let (reply, received) = oneshot::channel();
        self.routes.wait_for_reply(id, reply);
        let body = request.into();
        let frame = Frame::Request(RequestMessage { id, body });
        if self.outgoing.send(frame).is_err() {
            self.routes.replies().waiting.remove(&id);
        }
        Reply::to::<R>(received)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::fake_daemon::{connected_to_fake_daemon, next_request, reply};
    use super::*;
    use crate::protocol::ReplyBody;

    const PATIENCE: Duration = Duration::from_secs(5);

    #[tokio::test]
    async fn a_change_answered_with_anything_but_done_fails() {
        let (client, mut daemon_end) = connected_to_fake_daemon(4096).await;
        let seeing = client.set_seen(SessionId(7), true);
        let request = next_request(&mut daemon_end).await;

        reply(&mut daemon_end, request.id, ReplyBody::HasFolder(true)).await;

        let seen = tokio::time::timeout(PATIENCE, seeing).await;
        assert!(
            matches!(seen, Ok(Err(ClientError::UnexpectedReply))),
            "{seen:?}"
        );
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
    async fn a_request_made_after_the_daemon_hung_up_fails_rather_than_waiting_forever() {
        let (client, mut daemon_end) = connected_to_fake_daemon(4096).await;
        let first = client.close_session(SessionId(1));
        read_frame(&mut daemon_end).await.unwrap();
        drop(daemon_end);
        assert!(matches!(first.await, Err(ClientError::Disconnected)));
        let second = tokio::time::timeout(PATIENCE, client.close_session(SessionId(2))).await;
        assert!(
            matches!(second, Ok(Err(ClientError::Disconnected))),
            "{second:?}"
        );
    }

    #[tokio::test]
    async fn a_client_hears_when_the_daemon_hangs_up_and_after_it_has() {
        let (client, daemon_end) = connected_to_fake_daemon(4096).await;
        let closing = client.closed();

        drop(daemon_end);

        let heard = tokio::time::timeout(PATIENCE, closing).await;
        assert!(heard.is_ok());
        let again = tokio::time::timeout(PATIENCE, client.closed()).await;
        assert!(again.is_ok());
        assert!(client.is_closed());
    }

    #[tokio::test]
    async fn a_client_refuses_a_daemon_of_another_protocol() {
        let (client_end, mut daemon_end) = tokio::io::duplex(4096);
        let connecting = tokio::spawn(Client::connect(client_end));
        assert!(matches!(
            read_frame(&mut daemon_end).await.unwrap(),
            Some(Frame::Hello(_))
        ));
        let stranger = Hello {
            protocol: Hello::ours().protocol + 1,
            version: "0.0.0".to_owned(),
            ..Hello::ours()
        };
        write_frame(&mut daemon_end, &Frame::Hello(stranger))
            .await
            .unwrap();
        assert!(matches!(
            connecting.await.unwrap(),
            Err(ClientError::Handshake(
                HandshakeError::VersionMismatch { .. }
            ))
        ));
    }
}
