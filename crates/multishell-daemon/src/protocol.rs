//! What the app and a daemon say to each other: framed messages, JSON for
//! control and raw bytes for a session's streams. See docs/develop/daemon/overview.md.

mod compression;
mod frame;
mod handshake;
mod messages;
pub(crate) mod requests;

pub use frame::FrameError;
pub(crate) use frame::{Frame, read_frame, write_compressed_frame, write_frame};
pub use handshake::HandshakeError;
pub(crate) use handshake::Hello;
pub use messages::{
    ActionRun, ClipboardRequest, LaunchCommand, RequestFailure, SessionId, SessionLaunch,
    SessionProgram, SessionState, SessionSummary, StateDetail, StateNews, WindowAsk, WorkerSummary,
};
pub(crate) use messages::{Event, ReplyBody, ReplyMessage, RequestId};
pub(crate) use requests::{RequestBody, RequestMessage};
