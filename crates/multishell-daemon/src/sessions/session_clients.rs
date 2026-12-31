//! The apps attached to one session, and what each says of the pane it shows it in.

use tokio::sync::mpsc;

use crate::connection::ConnectionId;
use crate::protocol::Frame;

struct Subscriber {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
}

#[derive(Default)]
pub(super) struct SessionClients {
    subscribers: Vec<Subscriber>,
    /// The clients showing it in the pane they are looked at in, the last to look at the end.
    seen_by: Vec<ConnectionId>,
    /// What each client that said so says of its pane being on screen.
    visibility: Vec<(ConnectionId, bool)>,
}

impl SessionClients {
    pub(super) fn subscribe(&mut self, connection: ConnectionId, frames: mpsc::Sender<Frame>) {
        self.unsubscribe(connection);
        self.subscribers.push(Subscriber { connection, frames });
    }

    fn unsubscribe(&mut self, connection: ConnectionId) {
        self.subscribers
            .retain(|subscriber| subscriber.connection != connection);
    }

    /// What it said of its pane is taken back too.
    pub(super) fn forget(&mut self, connection: ConnectionId) {
        self.unsubscribe(connection);
        self.seen_by.retain(|seer| *seer != connection);
        self.visibility.retain(|(client, _)| *client != connection);
    }

    pub(super) fn set_seen(&mut self, connection: ConnectionId, is_seen: bool) {
        self.seen_by.retain(|seer| *seer != connection);
        if is_seen {
            self.seen_by.push(connection);
        }
    }

    pub(super) fn are_looking(&self) -> bool {
        !self.seen_by.is_empty()
    }

    pub(super) fn set_visible(&mut self, connection: ConnectionId, is_visible: bool) {
        self.visibility.retain(|(client, _)| *client != connection);
        self.visibility.push((connection, is_visible));
    }

    /// Counted as on screen while no client has said.
    pub(super) fn show_it(&self) -> bool {
        self.visibility.is_empty() || self.visibility.iter().any(|(_, is_visible)| *is_visible)
    }

    /// The one last looking at the session before any other, as a program would hear two
    /// answers. False where none took the question.
    pub(super) async fn ask_one(&self, question: Frame) -> bool {
        let looking = self.seen_by.iter().rev().find_map(|seer| {
            let mut subscribers = self.subscribers.iter();
            subscribers.find(|subscriber| subscriber.connection == *seer)
        });
        match looking.or(self.subscribers.last()) {
            Some(subscriber) => subscriber.frames.send(question).await.is_ok(),
            None => false,
        }
    }

    /// The last is given the frame itself; one whose channel has gone is dropped.
    pub(super) async fn broadcast(&mut self, frame: Frame) {
        let mut gone = Vec::new();
        let frames = std::iter::repeat_n(frame, self.subscribers.len());
        for ((index, subscriber), frame) in self.subscribers.iter().enumerate().zip(frames) {
            if subscriber.frames.send(frame).await.is_err() {
                gone.push(index);
            }
        }
        for index in gone.into_iter().rev() {
            self.subscribers.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscribed(clients: &mut SessionClients) -> (ConnectionId, mpsc::Receiver<Frame>) {
        let (connection, (frames, heard)) = (ConnectionId::next(), mpsc::channel(8));
        clients.subscribe(connection, frames);
        (connection, heard)
    }

    #[tokio::test]
    async fn a_question_goes_to_the_client_last_looking_else_to_the_newest() {
        let mut clients = SessionClients::default();
        assert!(!clients.ask_one(Frame::Ping).await);
        let (first, mut first_heard) = subscribed(&mut clients);
        let (_, mut newest_heard) = subscribed(&mut clients);

        assert!(clients.ask_one(Frame::Ping).await);
        assert!(first_heard.try_recv().is_err());
        assert!(newest_heard.try_recv().is_ok());

        clients.set_seen(ConnectionId::next(), true);
        clients.set_seen(first, true);
        assert!(clients.ask_one(Frame::Ping).await);
        assert!(first_heard.try_recv().is_ok());
        assert!(newest_heard.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_client_whose_channel_has_gone_is_dropped_and_the_rest_still_hear() {
        let mut clients = SessionClients::default();
        let (_, gone) = subscribed(&mut clients);
        let (_, mut heard) = subscribed(&mut clients);
        drop(gone);

        clients.broadcast(Frame::Ping).await;

        assert_eq!(heard.try_recv().ok(), Some(Frame::Ping));
        assert_eq!(clients.subscribers.len(), 1);
    }

    #[test]
    fn a_session_counts_as_on_screen_until_every_client_that_said_says_it_is_not() {
        let mut clients = SessionClients::default();
        let (one, other) = (ConnectionId::next(), ConnectionId::next());
        assert!(clients.show_it());
        clients.set_visible(one, false);
        assert!(!clients.show_it());
        clients.set_visible(other, true);
        assert!(clients.show_it());
        clients.forget(other);
        assert!(!clients.show_it());
        clients.forget(one);
        assert!(clients.show_it());
    }

    #[test]
    fn a_client_that_leaves_is_no_longer_looking() {
        let mut clients = SessionClients::default();
        let one = ConnectionId::next();
        clients.set_seen(one, true);
        assert!(clients.are_looking());
        clients.forget(one);
        assert!(!clients.are_looking());
    }
}
