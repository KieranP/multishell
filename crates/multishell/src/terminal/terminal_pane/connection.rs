//! What stands between a pane and its shell. See docs/design/terminals/sessions.md.

use std::time::Instant;

use multishell_daemon::{Client, SessionId};

pub(super) enum Connection {
    NotStarted,
    /// Until its host is there and has opened the session.
    Starting,
    Opened(OpenedSession),
    /// The notice of it is up and the session gone; the next key closes the pane.
    FailedAtStart,
}

pub(super) struct OpenedSession {
    /// The daemon of the pane's host, as last connected.
    pub(super) client: Client,
    pub(super) session: SessionId,
    /// When its host said the session had started.
    pub(super) opened_at: Instant,
}

impl Connection {
    pub(super) fn opened(&self) -> Option<&OpenedSession> {
        match self {
            Connection::Opened(opened) => Some(opened),
            Connection::NotStarted | Connection::Starting | Connection::FailedAtStart => None,
        }
    }

    pub(super) fn has_begun(&self) -> bool {
        !matches!(self, Connection::NotStarted)
    }

    /// The session ran on while its host was away.
    pub(super) fn reconnect(&mut self, client: Client) {
        if let Connection::Opened(opened) = self {
            opened.client = client;
        }
    }

    pub(super) fn fail_at_start(&mut self) {
        if let Connection::Opened(opened) = std::mem::replace(self, Connection::FailedAtStart) {
            opened.close();
        }
    }
}

impl OpenedSession {
    pub(super) fn close(&self) {
        drop(self.client.close_session(self.session));
    }
}
