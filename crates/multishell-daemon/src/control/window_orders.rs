//! What requests carry of the window: a side column to resize, the quick switcher's parts.

use multishell_core::shared::cycle_direction::CycleDirection;
use serde::{Deserialize, Serialize};

/// A side column whose edge is dragged, by the word `window` spells it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizablePanel {
    #[serde(rename = "files-panel")]
    FilesPanel,
    #[serde(rename = "sidebar")]
    Sidebar,
}

/// What `ui switcher` asks of the quick switcher; `None` leaves that part be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickSwitcherOrder {
    /// The scope by its command name, `all` or `files`, checked by the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<CycleDirection>,
    #[serde(default)]
    pub chooses_selected: bool,
}
