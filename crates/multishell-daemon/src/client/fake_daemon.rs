//! The daemon's end of a client's stream, for a test to speak.

use tokio::io::DuplexStream;

use super::Client;
use crate::protocol::{
    Frame, Hello, ReplyBody, ReplyMessage, RequestId, RequestMessage, read_frame, write_frame,
};

/// A client, and the daemon's end of its stream for the test to speak.
pub(super) async fn connected_to_fake_daemon(buffer: usize) -> (Client, DuplexStream) {
    let (client_end, mut daemon_end) = tokio::io::duplex(buffer);
    let connecting = tokio::spawn(Client::connect(client_end));
    read_frame(&mut daemon_end).await.unwrap();
    write_frame(&mut daemon_end, &Frame::Hello(Hello::ours()))
        .await
        .unwrap();
    (connecting.await.unwrap().unwrap(), daemon_end)
}

/// The next request the client sent, skipping its input.
pub(super) async fn next_request(daemon_end: &mut DuplexStream) -> RequestMessage {
    loop {
        if let Some(Frame::Request(request)) = read_frame(daemon_end).await.unwrap() {
            return request;
        }
    }
}

pub(super) async fn reply(daemon_end: &mut DuplexStream, id: RequestId, body: ReplyBody) {
    let reply = Frame::Reply(ReplyMessage {
        id,
        result: Ok(body),
    });
    write_frame(daemon_end, &reply).await.unwrap();
}
