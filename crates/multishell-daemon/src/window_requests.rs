//! The helper's requests only a window answers, forwarded to the client that
//! offered to answer them, and its answers taken back down the helper's socket.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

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
    /// A withdrawal waits on it, so the app never hears one before its request.
    request_sent: JoinHandle<()>,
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
        let request_sent = tokio::spawn(send_event(
            frames.clone(),
            Event::WindowRequest { ask, request },
        ));
        let requests = self.clone();
        reply.watch_for_hang_up(move || requests.withdraw(ask));
        let waiting = Waiting {
            connection,
            frames,
            reply,
            request_sent,
        };
        state.waiting.insert(ask, waiting);
    }

    fn withdraw(&self, ask: WindowAsk) {
        let withdrawn = self.state().waiting.remove(&ask);
        if let Some(Waiting {
            frames,
            request_sent,
            ..
        }) = withdrawn
        {
            tokio::spawn(async move {
                let _sent_or_gone = request_sent.await;
                send_event(frames, Event::WindowRequestWithdrawn { ask }).await;
            });
        }
    }

    /// An answer for a helper that has gone is dropped.
    pub(crate) fn answer(&self, ask: WindowAsk, reply: ControlReply) {
        let waiting = self.state().waiting.remove(&ask);
        if let Some(waiting) = waiting {
            send_encoded(waiting.reply, &reply);
        }
    }
}

async fn send_event(frames: mpsc::Sender<Frame>, event: Event) {
    let _client_gone = frames.send(Frame::Event(event)).await;
}

/// A reply that will not encode is dropped, which the helper reads as no answer.
fn send_encoded(socket: SocketReply, reply: &ControlReply) {
    if let Ok(line) = reply.encoded_line() {
        socket.send(line);
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::helper_socket::ReplyLane;

    async fn next_event(received: &mut mpsc::Receiver<Frame>) -> Event {
        let frame = tokio::time::timeout(Duration::from_secs(10), received.recv())
            .await
            .expect("a frame came in time")
            .expect("the answerer's queue stayed open");
        match frame {
            Frame::Event(event) => event,
            other => panic!("not an event: {other:?}"),
        }
    }

    #[test]
    fn a_withdrawal_reaches_the_app_after_the_request_it_withdraws() {
        let hang_up_runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let forwarding_runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let requests = WindowRequests::default();
        let (frames, mut received) = mpsc::channel(8);
        let (ours, helper) = UnixStream::pair().unwrap();
        let reply = SocketReply::new(
            OwnedFd::from(ours),
            Arc::new(ReplyLane::new(hang_up_runtime.handle().clone())),
        );

        let order = forwarding_runtime.block_on(async {
            requests.add_answerer(ConnectionId::next(), frames);
            requests.forward(ControlRequest::Info {}, reply);
            drop(helper);
            let deadline = Instant::now() + Duration::from_secs(10);
            while !requests.state().waiting.is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(50));
            let first = next_event(&mut received).await;
            let second = next_event(&mut received).await;
            (first, second)
        });

        assert!(matches!(order.0, Event::WindowRequest { .. }), "{order:?}");
        assert!(
            matches!(order.1, Event::WindowRequestWithdrawn { .. }),
            "{order:?}"
        );
    }
}
