//! The helper's requests only a window answers, forwarded to the client that
//! offered to answer them, and its answers taken back down the helper's socket.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc;

use crate::connection::ConnectionId;
use crate::control::{ControlRefusal, ControlReply, ControlRequest};
use crate::helper_socket::SocketReply;
use crate::protocol::{Event, Frame, WindowAsk};

#[derive(Clone, Default)]
pub(crate) struct WindowRequests {
    state: Arc<Mutex<Forwarded>>,
}

#[derive(Default)]
struct Forwarded {
    /// The latest to offer is asked.
    answerers: Vec<Answerer>,
    waiting: HashMap<WindowAsk, Waiting>,
    next_ask: u64,
}

struct Answerer {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
}

/// A helper waiting on the answer of the client it was forwarded to.
struct Waiting {
    connection: ConnectionId,
    frames: mpsc::Sender<Frame>,
    reply: SocketReply,
}

impl WindowRequests {
    fn state(&self) -> MutexGuard<'_, Forwarded> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn add_answerer(&self, connection: ConnectionId, frames: mpsc::Sender<Frame>) {
        let mut state = self.state();
        state
            .answerers
            .retain(|answerer| answerer.connection != connection);
        state.answerers.push(Answerer { connection, frames });
    }

    /// Its helpers' replies close unanswered, which the helper reads as an
    /// app that went before it could answer.
    pub(crate) fn forget(&self, connection: ConnectionId) {
        let mut state = self.state();
        state
            .answerers
            .retain(|answerer| answerer.connection != connection);
        state
            .waiting
            .retain(|_, waiting| waiting.connection != connection);
    }

    /// With no window to ask, the helper is told there is none.
    pub(crate) fn forward(&self, request: ControlRequest, mut reply: SocketReply) {
        let mut state = self.state();
        let Some(answerer) = state.answerers.last() else {
            drop(state);
            send_encoded(reply, &ControlReply::refused(ControlRefusal::NoWindow {}));
            return;
        };
        let (connection, frames) = (answerer.connection, answerer.frames.clone());
        let ask = WindowAsk(state.next_ask);
        state.next_ask += 1;
        let requests = self.clone();
        reply.watch_for_hang_up(move || {
            let withdrawn = requests.state().waiting.remove(&ask);
            if let Some(Waiting { frames, .. }) = withdrawn {
                send_event(frames, Event::WindowRequestWithdrawn { ask });
            }
        });
        let waiting = Waiting {
            connection,
            frames: frames.clone(),
            reply,
        };
        state.waiting.insert(ask, waiting);
        drop(state);
        send_event(frames, Event::WindowRequest { ask, request });
    }

    /// An answer for a helper that has gone is dropped.
    pub(crate) fn answer(&self, ask: WindowAsk, reply: ControlReply) {
        let waiting = self.state().waiting.remove(&ask);
        if let Some(waiting) = waiting {
            send_encoded(waiting.reply, &reply);
        }
    }
}

fn send_event(frames: mpsc::Sender<Frame>, event: Event) {
    tokio::spawn(async move {
        let _client_gone = frames.send(Frame::Event(event)).await;
    });
}

/// A reply that will not encode is dropped, which the helper reads as no answer.
fn send_encoded(socket: SocketReply, reply: &ControlReply) {
    if let Ok(line) = reply.encoded_line() {
        socket.send(line);
    }
}
