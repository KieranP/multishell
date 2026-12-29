//! Sessions the daemons of other builds still run on this host, which an app reaches through this
//! one. See docs/develop/daemon/other-builds.md.

mod link;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use tokio::sync::mpsc;
use uuid::Uuid;

use crate::blocking_work::on_blocking_thread;
use crate::protocol::requests::{FindSession, Instruction};
use crate::protocol::{
    FoundSession, Frame, ReplyBody, RequestBody, RequestFailure, RequestMessage, SessionId,
};
use crate::remote_host::{INSTALL_FOLDER, is_build_id};
use link::{Link, NoLink};

/// The other builds installed beside `build_folder`; none where that is no installed build.
pub(crate) fn other_builds_beside(build_folder: &Path) -> Vec<PathBuf> {
    let install_folder = build_folder
        .parent()
        .filter(|it| it.file_name().is_some_and(|name| name == INSTALL_FOLDER));
    let entries = install_folder.and_then(|folder| fs::read_dir(folder).ok());
    let is_build = |folder: &PathBuf| {
        let name = folder.file_name().and_then(|name| name.to_str());
        name.is_some_and(is_build_id)
    };
    entries
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| folder != build_folder && is_build(folder))
        .collect()
}

struct Route {
    pane: Uuid,
    link: Arc<Link>,
}

/// By session; a link lives as long as a session is routed over it.
#[derive(Clone, Default)]
struct Routes(Arc<Mutex<HashMap<SessionId, Route>>>);

impl Routes {
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Route>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn link_of(&self, session: SessionId) -> Option<Arc<Link>> {
        self.lock().get(&session).map(|route| route.link.clone())
    }
}

/// What asking a build's daemon came to, for as long as this connection lasts.
enum Reached {
    Linked(Weak<Link>),
    Not(NoLink),
}

/// One app connection's way to the sessions of other builds, which hears no more of them once
/// this is dropped.
#[derive(Clone)]
pub(crate) struct SessionsElsewhere {
    build_folder: Option<Arc<Path>>,
    to_app: mpsc::Sender<Frame>,
    routes: Routes,
    reached: Arc<tokio::sync::Mutex<HashMap<PathBuf, Reached>>>,
    /// Asked after once and run by no daemon.
    unknown: HashSet<SessionId>,
}

impl SessionsElsewhere {
    /// Of the builds beside `build_folder`; with none, every session is this daemon's.
    pub(crate) fn beside(
        build_folder: Option<&Path>,
        to_app: mpsc::Sender<Frame>,
    ) -> SessionsElsewhere {
        SessionsElsewhere {
            build_folder: build_folder.map(Arc::from),
            to_app,
            routes: Routes::default(),
            reached: Arc::default(),
            unknown: HashSet::new(),
        }
    }

    /// The pane's session where another build's daemon runs its program, routed from then on.
    pub(crate) async fn running_in(&self, pane: Uuid) -> Option<SessionId> {
        self.find(FindSession::RunningIn(pane)).await
    }

    /// `frame` back where its session is this daemon's to see to, as one no daemon runs is.
    pub(crate) async fn pass_on(
        &mut self,
        frame: Frame,
        is_ours: impl Fn(SessionId) -> bool,
    ) -> Option<Frame> {
        let session = match &frame {
            Frame::Request(request) => request.body.session(),
            Frame::Input { session, .. } => Some(*session),
            _ => None,
        };
        let Some(session) = session.filter(|_| self.build_folder.is_some()) else {
            return Some(frame);
        };
        let Some(link) = self.link_of(session, is_ours).await else {
            return Some(frame);
        };
        match frame {
            Frame::Request(RequestMessage {
                id,
                body: RequestBody::Instruction(Instruction::CloseSession { .. }),
            }) => {
                self.routes.lock().remove(&session);
                link.close(session);
                let done = Frame::reply(id, Ok(ReplyBody::Done));
                let _app_gone = self.to_app.send(done).await;
            }
            Frame::Request(request) => {
                let id = request.id;
                if !link.pass_on(request, session) {
                    let ended = Err(RequestFailure::NoSuchSession(session));
                    let _app_gone = self.to_app.send(Frame::reply(id, ended)).await;
                }
            }
            frame => link.send(frame),
        }
        None
    }

    /// Ends the pane's sessions in every other build's daemon; a failure where one that may run
    /// some did not answer.
    pub(crate) async fn close_pane(&self, pane: Uuid) -> Result<(), RequestFailure> {
        let mut is_every_one_closed = true;
        for folder in self.builds().await {
            let closed = match self.link_to(&folder).await {
                Ok(link) => link.ask(Instruction::ClosePane { pane }).await.is_some(),
                Err(NoLink::NotServed | NoLink::SpeaksAnother) => true,
                Err(NoLink::Silent) => false,
            };
            is_every_one_closed &= closed;
        }
        self.routes.lock().retain(|_, it| it.pane != pane);
        match is_every_one_closed {
            true => Ok(()),
            false => Err(RequestFailure::OtherBuildSilent),
        }
    }

    /// A pane reattaching over a new connection names a session this one has not routed yet.
    async fn link_of(
        &mut self,
        session: SessionId,
        is_ours: impl Fn(SessionId) -> bool,
    ) -> Option<Arc<Link>> {
        if is_ours(session) {
            return None;
        }
        if let Some(link) = self.routes.link_of(session) {
            return Some(link);
        }
        if self.unknown.contains(&session) {
            return None;
        }
        if self.find(FindSession::Named(session)).await.is_none() {
            self.unknown.insert(session);
        }
        self.routes.link_of(session)
    }

    async fn find(&self, sought: FindSession) -> Option<SessionId> {
        for folder in self.builds().await {
            let Ok(link) = self.link_to(&folder).await else {
                continue;
            };
            match link.ask(sought).await {
                Some(Ok(Some(FoundSession { session, pane }))) => {
                    self.routes.lock().insert(session, Route { pane, link });
                    return Some(session);
                }
                Some(_) => {}
                None => {
                    let mut reached = self.reached.lock().await;
                    reached.insert(folder, Reached::Not(NoLink::Silent));
                }
            }
        }
        None
    }

    async fn builds(&self) -> Vec<PathBuf> {
        let Some(build_folder) = self.build_folder.clone() else {
            return Vec::new();
        };
        let listed = on_blocking_thread(move || other_builds_beside(&build_folder));
        listed.await.unwrap_or_default()
    }

    /// Held over the connect, so panes opened at once share one link.
    async fn link_to(&self, folder: &Path) -> Result<Arc<Link>, NoLink> {
        let mut reached = self.reached.lock().await;
        match reached.get(folder) {
            Some(Reached::Not(failure)) => return Err(*failure),
            Some(Reached::Linked(link)) => {
                if let Some(link) = link.upgrade() {
                    return Ok(link);
                }
            }
            None => {}
        }
        let connected = Link::to(folder, self.to_app.clone(), self.routes.clone()).await;
        let kept = match &connected {
            Ok(link) => Reached::Linked(Arc::downgrade(link)),
            Err(failure) => Reached::Not(*failure),
        };
        reached.insert(folder.to_owned(), kept);
        connected
    }
}
