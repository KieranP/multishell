//! Where each of the daemon's frames goes: a reply to its asker, a session's to its attachment,
//! an event to its listener.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use multishell_git::TextSearchFileHits;
use tokio::sync::{Notify, mpsc, oneshot, watch};

use super::reply::ReplyResult;
use super::{SessionUpdate, WindowRequest, WorktreeStateEvent};
use crate::git_watch::GitStateEvent;
use crate::protocol::{
    Event, Frame, RequestFailure, RequestId, SessionId, SessionState, StateDetail, WindowAsk,
};

/// Git state kept for the first listener, as a reconnect's comes before the
/// app has taken it over; past this many, the rest are dropped.
const EARLY_GIT_EVENTS: usize = 4096;

pub(super) type SearchedFiles = Vec<TextSearchFileHits>;
type ReplySender = oneshot::Sender<ReplyResult>;

#[derive(Default)]
pub(super) struct PendingReplies {
    pub(super) waiting: HashMap<RequestId, ReplySender>,
    /// Each running search's, dropped with its reply, which ends its files.
    text_searches: HashMap<RequestId, mpsc::UnboundedSender<SearchedFiles>>,
    /// Set when the connection closes; no reply can come after it.
    is_disconnected: bool,
}

pub(super) type SessionStreams = HashMap<SessionId, SessionRoute>;

/// One attachment's updates, and a wake for a delivery waiting on room in
/// them, so an attachment let go of unread never holds the connection.
#[derive(Clone)]
pub(super) struct SessionRoute {
    pub(super) updates: mpsc::Sender<SessionUpdate>,
    pub(super) let_go: Arc<Notify>,
}

impl SessionRoute {
    pub(super) fn let_go(&self) {
        self.let_go.notify_one();
    }
}

#[derive(Default)]
pub(super) struct GitStateRoute {
    pub(super) events: Option<mpsc::UnboundedSender<GitStateEvent>>,
    pub(super) early: Vec<GitStateEvent>,
}

/// Each worktree's state is kept as it changes, so whoever takes the events
/// over, however late, starts from what stands.
#[derive(Default)]
pub(super) struct WorktreeStateRoute {
    pub(super) events: Option<mpsc::UnboundedSender<WorktreeStateEvent>>,
    pub(super) standing: HashMap<PathBuf, (SessionState, StateDetail)>,
}

pub(super) struct Routes {
    replies: Mutex<PendingReplies>,
    sessions: Mutex<SessionStreams>,
    window_requests: Mutex<Option<mpsc::UnboundedSender<WindowRequest>>>,
    /// Each unanswered window request's, dropped with its answer.
    withdrawals: Mutex<HashMap<WindowAsk, watch::Sender<bool>>>,
    git_state: Mutex<GitStateRoute>,
    worktree_states: Mutex<WorktreeStateRoute>,
    /// Set once the daemon's side of the stream has ended.
    pub(super) is_closed: watch::Sender<bool>,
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

impl Routes {
    pub(super) fn replies(&self) -> MutexGuard<'_, PendingReplies> {
        self.replies.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Once disconnected the sender is dropped, so the wait fails at once.
    pub(super) fn wait_for_reply(&self, id: RequestId, reply: ReplySender) {
        let mut replies = self.replies();
        if !replies.is_disconnected {
            replies.waiting.insert(id, reply);
        }
    }

    /// Once disconnected the sender is dropped, so the files end at once.
    pub(super) fn take_text_found(
        &self,
        id: RequestId,
        batches: mpsc::UnboundedSender<SearchedFiles>,
    ) {
        let mut replies = self.replies();
        if !replies.is_disconnected {
            replies.text_searches.insert(id, batches);
        }
    }

    pub(super) fn sessions(&self) -> MutexGuard<'_, SessionStreams> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn remove_session(&self, session: SessionId) {
        if let Some(route) = self.sessions().remove(&session) {
            route.let_go();
        }
    }

    pub(super) fn window_requests(
        &self,
    ) -> MutexGuard<'_, Option<mpsc::UnboundedSender<WindowRequest>>> {
        self.window_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn withdrawals(&self) -> MutexGuard<'_, HashMap<WindowAsk, watch::Sender<bool>>> {
        self.withdrawals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn git_state(&self) -> MutexGuard<'_, GitStateRoute> {
        self.git_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn worktree_states(&self) -> MutexGuard<'_, WorktreeStateRoute> {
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

    pub(super) async fn deliver(&self, frame: Frame) {
        let (session, update) = match frame {
            Frame::Reply(reply) => {
                let mut replies = self.replies();
                replies.text_searches.remove(&reply.id);
                if let Some(waiting) = replies.waiting.remove(&reply.id) {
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
            Frame::Event(Event::TextFound { request, files }) => {
                if let Some(batches) = self.replies().text_searches.get(&request) {
                    let _asker_gone = batches.send(files);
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
            Frame::Hello(_)
            | Frame::Request(_)
            | Frame::Input { .. }
            | Frame::Ping
            | Frame::Pong => return,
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
    pub(super) fn fail(&self, frame: &Frame, error: &serde_json::Error) {
        let Frame::Request(request) = frame else {
            return;
        };
        let mut replies = self.replies();
        replies.text_searches.remove(&request.id);
        if let Some(waiting) = replies.waiting.remove(&request.id) {
            let _asker_gone = waiting.send(Err(RequestFailure::Unencodable(error.to_string())));
        }
    }

    /// Every wait for a reply ends, and every session's updates with it.
    /// Closed first, so a request failing from here reads as a disconnection.
    pub(super) fn disconnect(&self) {
        self.is_closed.send_replace(true);
        let mut replies = self.replies();
        replies.waiting.clear();
        replies.text_searches.clear();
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

    use multishell_core::shared::terminal::TerminalSize;
    use multishell_git::{TextSearchEnd, TextSearchQuery};
    use multishell_subprocess::program_exit::ProgramExit;
    use uuid::Uuid;

    use super::*;
    use crate::client::SESSION_UPDATES;
    use crate::client::fake_daemon::{connected_to_fake_daemon, next_request, reply};
    use crate::protocol::{ReplyBody, write_frame};

    const PATIENCE: Duration = Duration::from_secs(5);

    fn file_found(path: &str) -> Vec<TextSearchFileHits> {
        vec![TextSearchFileHits {
            path: path.to_owned(),
            hits: Vec::new(),
        }]
    }

    #[tokio::test]
    async fn a_searchs_files_come_before_its_reply_and_end_with_it_and_with_the_connection() {
        let (client, mut daemon_end) = connected_to_fake_daemon(64 * 1024).await;
        let start = || {
            let query = TextSearchQuery::default();
            client.search_text(Uuid::new_v4(), PathBuf::from("/repo"), query)
        };
        let (mut found, end) = start();
        let request = next_request(&mut daemon_end).await.id;
        for path in ["a", "b"] {
            let batch = Event::TextFound {
                request,
                files: file_found(path),
            };
            write_frame(&mut daemon_end, &Frame::Event(batch))
                .await
                .unwrap();
            assert_eq!(found.recv().await, Some(file_found(path)));
        }
        let whole = TextSearchEnd { is_capped: false };
        reply(&mut daemon_end, request, ReplyBody::TextSearched(Ok(whole))).await;

        assert_eq!(found.recv().await, None);
        assert!(matches!(end.await, Ok(Ok(end)) if end == whole));

        let (mut cut_off, _) = start();
        drop(daemon_end);
        assert_eq!(cut_off.recv().await, None);
        client.closed().await;
        assert_eq!(start().0.recv().await, None);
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
        reply(&mut daemon_end, attach.id, ReplyBody::Attached(size)).await;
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
        reply(&mut daemon_end, attach.id, ReplyBody::Attached(size)).await;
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
            exit: Some(ProgramExit::Code(0)),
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
}
