//! What the app and a daemon say to each other: framed messages, JSON for
//! control and raw bytes for a session's streams. See Docs/develop/rust-daemon/overview.md.

mod frame;
mod handshake;
mod messages;
pub(crate) mod wire_path;

pub use frame::FrameError;
pub(crate) use frame::{Frame, read_frame, write_frame};
pub use handshake::HandshakeError;
pub(crate) use handshake::Hello;
pub use messages::{
    ActionRun, ClipboardRequest, ColorReports, DEFAULT_IMAGE_STORAGE_LIMIT,
    DEFAULT_SCROLLBACK_BYTES, Event, LaunchCommand, RequestFailure, SessionColors, SessionExit,
    SessionId, SessionLaunch, SessionState, SessionSummary, StateDetail, StateNews, TerminalRules,
    TerminalSize, WindowAsk, WorkerSummary,
};
pub(crate) use messages::{ReplyBody, ReplyMessage, RequestBody, RequestId, RequestMessage};
