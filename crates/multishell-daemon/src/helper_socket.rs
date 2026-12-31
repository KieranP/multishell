//! The Unix socket the `multishell` helper and shell integration speak to: lines in, at most one
//! answer a line. Both ends are here, so they share one wire.

mod address;
mod claim;
mod client;
mod deadline;
mod descriptor;
mod error;
mod line_buffer;
mod reply;
mod server;

pub(crate) use address::fits_an_address;
#[cfg(test)]
pub(crate) use address::tests::folder_of_length;
#[cfg(test)]
pub(crate) use claim::tests::ClaimHeldElsewhere;
pub(crate) use client::connected_stream;
pub use client::{request, send};
pub use error::{SocketError, SocketFailure, SocketFailureKind, SocketNoAnswer};
#[cfg(test)]
pub(crate) use reply::ReplyLane;
pub(crate) use reply::{SocketReply, SocketReplyChannel};
pub use server::MAX_LINE_LEN;
pub(crate) use server::{UnixSocketServer, is_served_elsewhere, listen_claimed};
