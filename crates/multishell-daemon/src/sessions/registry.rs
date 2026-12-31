//! The sessions there are, by id and by the pane each is in.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use super::SessionCommand;
use crate::protocol::requests::FindSession;
use crate::protocol::{FoundSession, RequestFailure, SessionId};

struct Registered {
    pane: Uuid,
    pid: i32,
    commands: mpsc::UnboundedSender<SessionCommand>,
    /// Its program has ended; the session stays until closed, to be attached to.
    has_exited: bool,
}

/// Shared between the daemon's tasks and the sessions'. A pane may have an ended session closing
/// beside the one that replaced it, never two that run.
#[derive(Clone, Default)]
pub(super) struct Registry(Arc<Mutex<HashMap<SessionId, Registered>>>);

/// A session, its program's pid while that runs, and what will say its terminal's memory.
type AskedMemory = (SessionId, Option<i32>, oneshot::Receiver<u64>);

impl Registry {
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Registered>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn add(
        &self,
        session: SessionId,
        pane: Uuid,
        pid: i32,
        commands: mpsc::UnboundedSender<SessionCommand>,
    ) {
        let registered = Registered {
            pane,
            pid,
            commands,
            has_exited: false,
        };
        self.lock().insert(session, registered);
    }

    pub(super) fn note_exited(&self, session: SessionId) {
        if let Some(registered) = self.lock().get_mut(&session) {
            registered.has_exited = true;
        }
    }

    pub(super) fn remove(&self, session: SessionId) {
        self.lock().remove(&session);
    }

    pub(super) fn has(&self, session: SessionId) -> bool {
        self.lock().contains_key(&session)
    }

    pub(super) fn find(&self, sought: FindSession) -> Option<FoundSession> {
        match sought {
            FindSession::RunningIn(pane) => self
                .running_in(pane)
                .map(|session| FoundSession { session, pane }),
            FindSession::Named(session) => {
                let pane = self.lock().get(&session)?.pane;
                Some(FoundSession { session, pane })
            }
        }
    }

    pub(super) fn running_in(&self, pane: Uuid) -> Option<SessionId> {
        let registry = self.lock();
        let mut panes = registry.iter().filter(|(_, it)| it.pane == pane);
        panes
            .find(|(_, it)| !it.has_exited)
            .map(|(session, _)| *session)
    }

    /// The session a report naming `pane` is for: the running one, else one that has ended.
    pub(super) fn reported_to(&self, pane: Uuid) -> Option<SessionId> {
        self.running_in(pane).or_else(|| {
            let registry = self.lock();
            let mut panes = registry.iter().filter(|(_, it)| it.pane == pane);
            panes.next().map(|(session, _)| *session)
        })
    }

    pub(super) fn has_running_program(&self) -> bool {
        self.lock().values().any(|it| !it.has_exited)
    }

    pub(super) fn send(
        &self,
        session: SessionId,
        command: SessionCommand,
    ) -> Result<(), RequestFailure> {
        self.lock()
            .get(&session)
            .and_then(|registered| registered.commands.send(command).ok())
            .ok_or(RequestFailure::NoSuchSession(session))
    }

    pub(super) fn send_to_each(&self, command: impl Fn() -> SessionCommand) {
        for registered in self.lock().values() {
            let _ended_already = registered.commands.send(command());
        }
    }

    /// One whose program has ended included.
    pub(super) fn close_pane(&self, pane: Uuid) {
        for registered in self.lock().values().filter(|it| it.pane == pane) {
            let _closed_already = registered.commands.send(SessionCommand::Close);
        }
    }

    pub(super) fn ask_memories(&self) -> Vec<AskedMemory> {
        self.lock()
            .iter()
            .map(|(&session, registered)| {
                let (answer, memory) = oneshot::channel();
                let _ended_meanwhile = registered.commands.send(SessionCommand::ReadMemory(answer));
                let pid = (!registered.has_exited).then_some(registered.pid);
                (session, pid, memory)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENDED: SessionId = SessionId(1);
    const RUNNING: SessionId = SessionId(2);

    fn pane_with_an_ended_and_a_running_session() -> (Registry, Uuid) {
        let (registry, pane) = (Registry::default(), Uuid::new_v4());
        for session in [ENDED, RUNNING] {
            registry.add(session, pane, 1, mpsc::unbounded_channel().0);
        }
        registry.note_exited(ENDED);
        (registry, pane)
    }

    #[test]
    fn a_pane_whose_ended_session_is_still_closing_answers_for_its_running_one() {
        // Each map hashes with its own seed, so some runs list the ended one first.
        for _ in 0..64 {
            let (registry, pane) = pane_with_an_ended_and_a_running_session();

            assert_eq!(registry.running_in(pane), Some(RUNNING));
            assert_eq!(registry.reported_to(pane), Some(RUNNING));
            let found = registry.find(FindSession::RunningIn(pane));
            assert_eq!(found.map(|it| it.session), Some(RUNNING));
        }
    }

    #[test]
    fn an_ended_session_alone_in_its_pane_still_hears_reports_and_runs_nothing() {
        let (registry, pane) = pane_with_an_ended_and_a_running_session();
        registry.remove(RUNNING);

        assert_eq!(registry.running_in(pane), None);
        assert_eq!(registry.reported_to(pane), Some(ENDED));
        assert!(!registry.has_running_program());
        assert!(registry.find(FindSession::Named(ENDED)).is_some());
    }
}
