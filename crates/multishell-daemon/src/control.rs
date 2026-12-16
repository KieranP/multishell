//! What travels on the helper's socket: the helper's requests and the app's
//! replies, and the session reports hooks and shells send. The Swift app's
//! lines, byte for byte; see Docs/develop/rust-helper.md.

pub mod control_id;
mod control_key;
mod reply;
mod request;
mod session_report;
mod worker_report;

pub mod wire_uuid;

pub use control_key::{ControlKey, ControlKeyModifier};
pub use multishell_core::shared::json::pretty_text as pretty_json;
/// What a split, a move or a resize request names, and checks, as the helper does.
pub use multishell_core::shared::layout::{SplitAxis, TabPlacement, all_weights_usable};
pub use reply::{ControlRefusal, ControlReply};
pub use request::{
    CONTROL_PROTOCOL_VERSION, ControlRequest, ControlSettingsPage, ControlView, FindBarAction,
    NewTabOrder, NewWorktreeOrder, ProjectReference, QuickSwitcherOrder, ResizablePanel,
    ReviewCommentOrder, SplitPaneOrder, WorktreeRemovalOrder, WorktreeUpdateOrder,
};
pub(crate) use session_report::{LONGEST_IDENTIFIER, bounded_message, bounded_report};
pub use session_report::{
    LONGEST_WORKERS_OUT, REPORT_PROTOCOL_VERSION, ROSTER_CAPACITY, ReportedState,
    SessionStateReport,
};
pub use worker_report::{WorkerPhase, WorkerReport};
