//! The Unix socket the `multishell` helper and shell integration speak to:
//! lines in, at most one answer back per line. The daemon serves it; the
//! helper's blocking client is here too, so both ends share one wire.

mod address;
mod claim;
mod client;
mod deadline;
mod descriptor;
mod error;
mod line_buffer;
mod reply;
mod server;

pub use client::{request, send};
pub use error::{SocketError, SocketFailure, SocketFailureKind, SocketNoAnswer, system_reason};
#[cfg(test)]
pub(crate) use reply::ReplyLane;
pub(crate) use reply::{SocketReply, SocketReplyChannel};
pub use server::MAX_LINE_LEN;
pub(crate) use server::{UnixSocketServer, is_listening, listen_claimed};
