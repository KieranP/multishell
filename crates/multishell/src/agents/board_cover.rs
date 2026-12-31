//! Whether the Agents Dashboard covers the selected worktree's tabs.

use gpui::App;

use crate::detail_cover::{DetailCover, cover_detail, dismiss_cover, shown_cover};

pub(crate) fn is_board_shown(cx: &App) -> bool {
    shown_cover(cx) == Some(DetailCover::AgentsDashboard)
}

pub(crate) fn set_board_shown(is_shown: bool, cx: &mut App) {
    if is_shown {
        cover_detail(DetailCover::AgentsDashboard, cx);
    } else {
        dismiss_cover(DetailCover::AgentsDashboard, cx);
    }
}

/// The menu key, which goes back to the worktree the second time.
pub(crate) fn toggle_board(cx: &mut App) {
    set_board_shown(!is_board_shown(cx), cx);
}
