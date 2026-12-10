//! What travels on the helper's socket: the helper's requests and the app's
//! replies, and the session reports hooks and shells send. The Swift app's
//! lines, byte for byte; see Docs/develop/rust-helper.md.

pub mod control_id;
mod reply;
mod request;
mod session_report;

pub mod wire_uuid;

pub use multishell_core::shared::json::pretty_text as pretty_json;
/// What a split, a move or a resize request names, and checks, as the helper does.
pub use multishell_core::shared::layout::{SplitAxis, TabPlacement, all_weights_usable};
pub use reply::{ControlRefusal, ControlReply};
pub use request::{
    CONTROL_PROTOCOL_VERSION, ControlRequest, NewTabOrder, NewWorktreeOrder, ProjectReference,
    SplitPaneOrder, WorktreeRemovalOrder,
};
pub use session_report::{REPORT_PROTOCOL_VERSION, ReportedState, SessionStateReport};
