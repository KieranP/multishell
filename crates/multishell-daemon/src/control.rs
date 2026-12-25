//! What travels on the helper's socket: requests, replies and the session reports hooks and
//! shells send. See docs/develop/helper.md.

pub mod control_id;
mod control_key;
mod described_pane;
mod reply;
mod request;
mod scroll_order;
mod session_report;
mod worker_report;

pub mod wire_uuid;

pub use control_id::{ProjectControlId, WorktreeControlId};
pub use control_key::{ControlKey, ControlKeyModifier};
pub use described_pane::DescribedPane;
pub use multishell_core::shared::json::pretty_text as pretty_json;
/// What a split, a move or a resize request names, and checks, as the helper does.
pub use multishell_core::shared::layout::{SplitAxis, TabPlacement, all_weights_usable};
pub use reply::{ControlRefusal, ControlReply};
pub use request::{
    CONTROL_PROTOCOL_VERSION, ControlRequest, ControlSettingsPage, ControlView, FindBarAction,
    NewTabOrder, NewWorktreeOrder, ProjectReference, QuickSwitcherOrder, ResizablePanel,
    ReviewCommentOrder, SplitPaneOrder, WorktreeRemovalOrder, WorktreeUpdateOrder,
};
pub use scroll_order::{ScrollOrder, ScrollTarget};
#[cfg(test)]
pub(crate) use session_report::LONGEST_WORKERS_OUT;
pub(crate) use session_report::{LONGEST_IDENTIFIER, ROSTER_CAPACITY, bounded_message};
pub use session_report::{REPORT_PROTOCOL_VERSION, ReportedState, SessionStateReport};
pub use worker_report::{WorkerPhase, WorkerReport};
