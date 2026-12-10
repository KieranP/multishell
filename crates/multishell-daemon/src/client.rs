//! The app's side of a connection to one host's daemon.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

use crate::agent_detection::HostAgents;
use crate::auto_rename::{RenameOutcome, RenameRun};
use crate::control::{ControlReply, ControlRequest, SessionStateReport};
use crate::git::{FolderKind, ListedWorktree, WorktreeStatus};
use crate::git_watch::{GitStateEvent, GitWatchOrder};
use crate::protocol::{
    Event, Frame, FrameError, HandshakeError, Hello, ReplyBody, RequestBody, RequestFailure,
    RequestId, RequestMessage, SessionExit, SessionId, SessionLaunch, SessionState, SessionSummary,
    StateDetail, StateNews, TerminalSize, WindowAsk, read_frame, write_frame,
};
use crate::worktrees::{
    BranchOutcome, BranchRemoval, HookRun, RemovalFacts, WorktreeAddition, WorktreeRemoval,
};

/// Updates buffered for one session before the connection waits for the app.
const SESSION_UPDATES: usize = 256;
/// A paste goes in frames of at most this, well inside the frame limit.
const INPUT_CHUNK: usize = 64 * 1024;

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
    /// The screen and history as VT text, for a terminal of the attach's size.
    Snapshot(Vec<u8>),
    Output(Vec<u8>),
    Changed(SessionSummary),
    /// A change of the dot worth a banner, as it landed; never in a snapshot.
    News(StateNews),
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
#[derive(Clone, Debug, PartialEq)]
pub struct WindowRequest {
    pub ask: WindowAsk,
    pub request: ControlRequest,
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
type SessionStreams = HashMap<SessionId, mpsc::Sender<SessionUpdate>>;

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
    git_state: Mutex<Option<mpsc::UnboundedSender<GitStateEvent>>>,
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
                    Err(_) => break,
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
        self.routes.sessions().insert(session, sender);
        let reply = self.request(RequestBody::Attach { session }).await;
        match reply {
            Ok(ReplyBody::Attached { size }) => Ok(Attachment { size, updates }),
            other => {
                self.routes.sessions().remove(&session);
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

    pub async fn remove_worktree(&self, removal: WorktreeRemoval) -> Result<(), ClientError> {
        match self.request(RequestBody::RemoveWorktree(removal)).await? {
            ReplyBody::Done => Ok(()),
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

    /// The user's own clear of the session's dot.
    pub fn clear_state(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        let reply = self.request(RequestBody::ClearState { session });
        async move { reply.await.map(|_| ()) }
    }

    pub fn close_session(
        &self,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ClientError>> + use<> {
        self.routes.sessions().remove(&session);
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

    /// What the git watch finds, from now on; a later call takes them over.
    pub fn git_state_events(&self) -> mpsc::UnboundedReceiver<GitStateEvent> {
        let (sender, events) = mpsc::unbounded_channel();
        *self.routes.git_state() = Some(sender);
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

    /// Asked once of the login shell a daemon runs, the answer kept after.
    pub fn find_agents(&self) -> impl Future<Output = Result<HostAgents, ClientError>> + use<> {
        let reply = self.request(RequestBody::FindAgents);
        async move {
            match reply.await? {
                ReplyBody::Agents(agents) => Ok(agents),
                _ => Err(ClientError::UnexpectedReply),
            }
        }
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

    /// Sent as it is called; the helper may have gone, which is no failure.
    pub fn answer_window_request(&self, ask: WindowAsk, reply: ControlReply) {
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

    fn window_requests(
        &self,
    ) -> std::sync::MutexGuard<'_, Option<mpsc::UnboundedSender<WindowRequest>>> {
        self.window_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn git_state(&self) -> std::sync::MutexGuard<'_, Option<mpsc::UnboundedSender<GitStateEvent>>> {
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
            Frame::Snapshot { session, bytes } => (session, SessionUpdate::Snapshot(bytes)),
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
                    let _nobody_answers = requests.send(WindowRequest { ask, request });
                }
                return;
            }
            Frame::Event(Event::GitState(event)) => {
                if let Some(events) = &*self.git_state() {
                    let _nobody_listens = events.send(event);
                }
                return;
            }
            Frame::Hello(_) | Frame::Request(_) | Frame::Input { .. } => return,
        };
        let is_last = matches!(update, SessionUpdate::Exited(_));
        let stream = if is_last {
            self.sessions().remove(&session)
        } else {
            self.sessions().get(&session).cloned()
        };
        if let Some(stream) = stream
            && stream.send(update).await.is_err()
        {
            self.sessions().remove(&session);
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
    fn disconnect(&self) {
        let mut replies = self.replies();
        replies.waiting.clear();
        replies.is_disconnected = true;
        drop(replies);
        self.sessions().clear();
        *self.window_requests() = None;
        *self.git_state() = None;
        *self.worktree_states() = WorktreeStateRoute::default();
        self.is_closed.send_replace(true);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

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
