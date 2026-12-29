//! What travels on the helper's socket: requests, replies and the session reports hooks and
//! shells send. See docs/develop/helper.md.

pub mod control_id;
mod control_key;
mod described_pane;
mod reply;
mod request;
mod scroll_order;
mod session_report;
mod tab_orders;
mod view_words;
mod window_orders;
mod worker_report;
mod worktree_orders;

pub mod wire_uuid;

pub use control_id::{ProjectControlId, WorktreeControlId};
pub use control_key::{ControlKey, ControlKeyModifier};
pub use described_pane::DescribedPane;
pub use reply::{ControlRefusal, ControlReply};
pub use request::{CONTROL_PROTOCOL_VERSION, ControlRequest};
pub use scroll_order::{ScrollOrder, ScrollTarget};
#[cfg(test)]
pub(crate) use session_report::LONGEST_WORKERS_OUT;
pub(crate) use session_report::{LONGEST_IDENTIFIER, ROSTER_CAPACITY, bounded_message};
pub use session_report::{REPORT_PROTOCOL_VERSION, ReportedState, SessionStateReport};
pub use tab_orders::{
    FindBarAction, NewTabOrder, PaneProgramOrder, ReviewCommentOrder, SplitPaneOrder,
};
pub use view_words::{ControlSettingsPage, ControlView};
pub use window_orders::{QuickSwitcherOrder, ResizablePanel};
#[cfg(test)]
pub(crate) use worker_report::tests::{shell, typed};
pub use worker_report::{WorkerPhase, WorkerReport};
pub use worktree_orders::{
    NewWorktreeOrder, ProjectReference, WorktreeRemovalOrder, WorktreeUpdateOrder,
};
