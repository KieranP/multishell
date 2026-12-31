//! One connection to another build's daemon, whose sessions' frames go on to the app as they come.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use super::Routes;
use crate::blocking_work::on_blocking_thread;
use crate::helper_socket::connected_stream;
use crate::host_daemon::daemon_socket_in;
use crate::protocol::requests::{Instruction, Request};
use crate::protocol::{
    Event, Frame, Hello, ReplyBody, RequestFailure, RequestId, RequestMessage, SessionId,
    read_frame, read_hello, write_frame,
};

/// On one machine an answer takes milliseconds, and a daemon that gives none holds up a pane.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// This daemon's own requests count from here, past any the app will number.
const FIRST_OWN_REQUEST: u64 = 1 << 63;

type Answer = Result<ReplyBody, RequestFailure>;

/// Why another build's daemon was not linked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoLink {
    /// No daemon listens there.
    NotServed,
    /// It knows sessions by other messages than this build.
    SpeaksAnother,
    /// It may run sessions, and answered nothing in time.
    Silent,
}

enum Waiting {
    /// The app's own request, about this session.
    App(SessionId),
    Here(oneshot::Sender<Answer>),
}

/// The requests yet to be answered; `None` once the daemon has hung up.
struct Unanswered(Mutex<Option<HashMap<RequestId, Waiting>>>);

impl Unanswered {
    fn lock(&self) -> MutexGuard<'_, Option<HashMap<RequestId, Waiting>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the daemon was still there to answer it.
    fn add(&self, id: RequestId, waiting: Waiting) -> bool {
        let mut unanswered = self.lock();
        let Some(unanswered) = unanswered.as_mut() else {
            return false;
        };
        unanswered.insert(id, waiting);
        true
    }

    fn take(&self, id: RequestId) -> Option<Waiting> {
        self.lock().as_mut()?.remove(&id)
    }
}

/// Hangs up as the last of its sessions is let go of.
pub(super) struct Link {
    /// Unbounded as a session's own queue is, and in the order the app sent.
    frames: mpsc::UnboundedSender<Frame>,
    unanswered: Arc<Unanswered>,
    next_request: AtomicU64,
}

impl Link {
    pub(super) async fn to(
        build_folder: &Path,
        to_app: mpsc::Sender<Frame>,
        routes: Routes,
    ) -> Result<Arc<Link>, NoLink> {
        let socket = daemon_socket_in(build_folder);
        // Off the runtime, as Linux waits out a full backlog.
        let connecting = on_blocking_thread(move || {
            let stream = connected_stream(&socket).ok()?;
            stream.set_nonblocking(true).ok()?;
            Some(stream)
        });
        let connected = timeout(ANSWER_WAIT, connecting).await;
        let stream = connected
            .map_err(|_| NoLink::Silent)?
            .ok()
            .flatten()
            .ok_or(NoLink::NotServed)?;
        let mut stream = UnixStream::from_std(stream).map_err(|_| NoLink::NotServed)?;
        let hello = timeout(ANSWER_WAIT, hellos_exchanged(&mut stream))
            .await
            .map_err(|_| NoLink::Silent)?
            .ok_or(NoLink::NotServed)?;
        hello
            .check_for_sessions()
            .map_err(|_| NoLink::SpeaksAnother)?;
        Ok(Link::over(stream, to_app, routes))
    }

    fn over(stream: UnixStream, to_app: mpsc::Sender<Frame>, routes: Routes) -> Arc<Link> {
        let (reader, mut writer) = stream.into_split();
        let (frames, mut queued) = mpsc::unbounded_channel::<Frame>();
        tokio::spawn(async move {
            while let Some(frame) = queued.recv().await {
                if write_frame(&mut writer, &frame).await.is_err() {
                    break;
                }
            }
            let _closed_already = writer.shutdown().await;
        });
        let link = Arc::new(Link {
            frames,
            unanswered: Arc::new(Unanswered(Mutex::new(Some(HashMap::new())))),
            next_request: AtomicU64::new(FIRST_OWN_REQUEST),
        });
        let hearing = Hearing {
            link: Arc::downgrade(&link),
            unanswered: link.unanswered.clone(),
            to_app,
            routes,
        };
        tokio::spawn(hearing.until_hung_up(reader));
        link
    }

    pub(super) fn send(&self, frame: Frame) {
        let _hung_up = self.frames.send(frame);
    }

    /// Whether the daemon will see to it, its reply going straight to the app.
    pub(super) fn pass_on(&self, request: RequestMessage, session: SessionId) -> bool {
        let will_be_answered = self.unanswered.add(request.id, Waiting::App(session));
        if will_be_answered {
            self.send(Frame::Request(request));
        }
        will_be_answered
    }

    /// `None` where the daemon hung up or stayed silent.
    pub(super) async fn ask<R: Request>(
        &self,
        request: R,
    ) -> Option<Result<R::Answer, RequestFailure>> {
        let id = self.next_own_request();
        let (answer, answered) = oneshot::channel();
        if !self.unanswered.add(id, Waiting::Here(answer)) {
            return None;
        }
        self.send(Frame::Request(RequestMessage {
            id,
            body: request.into(),
        }));
        let answer = timeout(ANSWER_WAIT, answered).await.ok()?.ok()?;
        match answer {
            Ok(reply) => R::answer_in(reply).map(Ok),
            Err(failure) => Some(Err(failure)),
        }
    }

    /// Read by the daemon before the hang-up that may follow it.
    pub(super) fn close(&self, session: SessionId) {
        self.send(Frame::Request(RequestMessage {
            id: self.next_own_request(),
            body: Instruction::CloseSession { session }.into(),
        }));
    }

    fn next_own_request(&self) -> RequestId {
        RequestId(self.next_request.fetch_add(1, Ordering::Relaxed))
    }
}

async fn hellos_exchanged(stream: &mut UnixStream) -> Option<Hello> {
    let ours = Frame::Hello(Hello::to_another_daemon());
    write_frame(stream, &ours).await.ok()?;
    read_hello(stream).await.ok()?.ok()
}

/// What the daemon says, passed on to the app until it hangs up.
struct Hearing {
    /// Weak, or a link would outlive its sessions.
    link: Weak<Link>,
    unanswered: Arc<Unanswered>,
    to_app: mpsc::Sender<Frame>,
    routes: Routes,
}

impl Hearing {
    async fn until_hung_up(self, mut reader: impl AsyncRead + Unpin) {
        while let Ok(Some(frame)) = read_frame(&mut reader).await {
            match frame {
                Frame::Ping => {
                    if let Some(link) = self.link.upgrade() {
                        link.send(Frame::Pong);
                    }
                }
                Frame::Reply(reply) => match self.unanswered.take(reply.id) {
                    Some(Waiting::App(_)) => self.tell_app(Frame::Reply(reply)).await,
                    Some(Waiting::Here(answer)) => {
                        let _gave_up_waiting = answer.send(reply.result);
                    }
                    None => {}
                },
                frame => self.tell_app(frame).await,
            }
        }
        self.tell_app_of_its_end().await;
    }

    /// Its sessions' shells have gone with it.
    async fn tell_app_of_its_end(self) {
        let unanswered = self.unanswered.lock().take();
        for (id, waiting) in unanswered.into_iter().flatten() {
            if let Waiting::App(session) = waiting {
                let ended = Err(RequestFailure::NoSuchSession(session));
                self.tell_app(Frame::reply(id, ended)).await;
            }
        }
        let mut lost = Vec::new();
        self.routes.lock().retain(|session, route| {
            let is_its_own = Weak::ptr_eq(&Arc::downgrade(&route.link), &self.link);
            if is_its_own {
                lost.push(*session);
            }
            !is_its_own
        });
        for session in lost {
            let exited = Event::SessionExited {
                session,
                exit: None,
            };
            self.tell_app(Frame::Event(exited)).await;
        }
    }

    async fn tell_app(&self, frame: Frame) {
        let _app_gone = self.to_app.send(frame).await;
    }
}
