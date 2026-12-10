//! What runs on the machine a worktree lives on: so far, terminal sessions,
//! what their shells report and the helper's socket, served to the app over
//! the protocol. Docs/develop/rust-daemon.md.

mod client;
mod connection;
pub mod control;
mod daemon;
mod executable;
mod git;
pub mod helper_socket;
mod process;
mod protocol;
mod pty;
mod sessions;
mod shell_integration;
mod state_paths;
mod window_requests;

pub use client::{Attachment, Client, ClientError, SessionUpdate, WindowRequest};
pub use connection::connect_in_process;
pub use daemon::DaemonSetup;
pub use git::FolderKind;
pub use protocol::{
    FrameError, HandshakeError, LaunchCommand, RequestFailure, SessionExit, SessionId,
    SessionLaunch, SessionState, SessionSummary, TerminalSize, WindowAsk,
};
pub use state_paths::StatePaths;
