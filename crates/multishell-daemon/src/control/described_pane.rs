use serde::Deserialize;
use serde_json::Value;

use super::control_id::WorktreeControlId;

/// What the helper reads back of a pane as `panes show` prints it. The app writes
/// more, and its own test reads what it writes as this.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DescribedPane {
    /// Every pane has one.
    pub worktree: WorktreeControlId,
    /// `ReportedState`'s word, `None` where it shows no dot.
    pub state: Option<String>,
    /// `None` with no find bar up.
    pub find: Option<Value>,
}
