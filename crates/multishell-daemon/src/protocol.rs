//! What the app and a daemon say to each other: framed messages, JSON for
//! control and raw bytes for a session's streams. See docs/develop/daemon/overview.md.

mod compression;
mod frame;
mod handshake;
mod messages;
pub(crate) mod requests;
#[cfg(test)]
mod session_messages_tests;
mod session_summary;

pub use frame::FrameError;
pub(crate) use frame::{Frame, read_frame, write_compressed_frame, write_frame};
pub use handshake::HandshakeError;
pub(crate) use handshake::{Hello, read_hello};
pub use messages::{
    ClipboardRequest, LaunchCommand, RequestFailure, SessionId, SessionLaunch, SessionProgram,
    WindowAsk,
};
pub(crate) use messages::{Event, FoundSession, ReplyBody, RequestId};
pub(crate) use requests::{RequestBody, RequestMessage};
pub use session_summary::{
    ActionRun, SessionState, SessionSummary, StateDetail, StateNews, WorkerSummary,
};
