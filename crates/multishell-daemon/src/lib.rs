//! What runs on the machine a worktree lives on: so far, terminal sessions
//! served to the app over the protocol. Docs/develop/rust-daemon.md.

mod client;
mod connection;
mod process;
mod protocol;
mod pty;
mod sessions;

pub use client::{Attachment, Client, ClientError, SessionUpdate};
pub use connection::connect_in_process;
pub use protocol::{
    FrameError, HandshakeError, LaunchCommand, RequestFailure, SessionExit, SessionId,
    SessionLaunch, TerminalSize,
};
