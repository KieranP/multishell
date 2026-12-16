//! Ghostty's actions for tabs, splits and the window, which the pane hands on.

use multishell_core::model::tabs::PaneDirection;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::layout::SplitAxis;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WindowAction {
    NewTab,
    ClosePane,
    CloseTab,
    StepTab(CycleDirection),
    /// Counted from one.
    ShowTab(usize),
    ShowLastTab,
    /// Places along its strip, back where negative.
    MoveTab(isize),
    SetTabTitle(String),
    RenameTab,
    /// `None` for along the pane's longer side.
    SplitPane(Option<SplitAxis>),
    StepPane(CycleDirection),
    FocusPaneBeside(PaneDirection),
    ResizePane {
        direction: PaneDirection,
        points: u16,
    },
    EqualizePanes,
    CommandPalette,
    FullScreen,
    Zoom,
    HideApp,
    Settings,
    RereadGhosttyFile,
    Quit,
}

pub(super) fn pane_direction(name: &str) -> Option<PaneDirection> {
    Some(match name {
        "left" => PaneDirection::Left,
        "right" => PaneDirection::Right,
        "up" | "top" => PaneDirection::Up,
        "down" | "bottom" => PaneDirection::Down,
        _ => return None,
    })
}
