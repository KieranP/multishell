//! Which tab, pane or group a shortcut moves to, and how the panes it moves
//! between are marked.

use multishell_core::model::tabs::{GroupId, TabId, TerminalTab};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::cycle_direction::{CycleDirection, neighbour};
use multishell_core::shared::id::SessionId;

/// A tab picked by its place in its strip, as Cmd+1 to Cmd+9 pick one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPosition {
    /// Counted from one.
    Number(usize),
    Last,
}

/// A number past the last tab picks nothing, as a browser's does.
pub(crate) fn tab_at(strip: &[TabId], position: TabPosition) -> Option<TabId> {
    match position {
        TabPosition::Number(number) => number.checked_sub(1).and_then(|it| strip.get(it)),
        TabPosition::Last => strip.last(),
    }
    .copied()
}

/// The pane after or before the tab's focused one, in reading order, wrapping.
pub(crate) fn neighbouring_pane(tab: &TerminalTab, direction: CycleDirection) -> Option<SessionId> {
    let order = tab.root.session_ids_in_reading_order();
    neighbour(&order, direction, |id| *id == tab.focused_session_id).copied()
}

/// The group beside the worktree's focused one, wrapping.
pub(crate) fn neighbouring_group(
    workspace: &SavedWorkspace,
    worktree: &std::path::Path,
    direction: CycleDirection,
) -> Option<GroupId> {
    let focused = workspace.focused_group(worktree)?.id;
    let groups: Vec<GroupId> = workspace.groups_in(worktree).map(|it| it.id).collect();
    neighbour(&groups, direction, |id| *id == focused).copied()
}

/// The ring marks the focused pane only where there is another to tell it from.
pub(crate) fn shows_focus_ring(is_split: bool, group_count: usize) -> bool {
    is_split || group_count > 1
}

/// Which pane of its tab a row is, counted from one; `None` for a tab's only pane.
fn pane_number(index: usize, pane_count: usize) -> Option<usize> {
    (pane_count > 1).then_some(index + 1)
}

/// A tab's panes as the sidebar and the board list them, each with its number.
pub(crate) fn numbered_panes(tab: &TerminalTab) -> Vec<(SessionId, Option<usize>)> {
    let order = tab.root.session_ids_in_reading_order();
    let count = order.len();
    order
        .into_iter()
        .enumerate()
        .map(|(index, pane)| (pane, pane_number(index, count)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_core::model::tabs::PaneNode;
    use multishell_core::shared::layout::SplitAxis;

    use super::*;

    #[test]
    fn a_tab_number_picks_that_tab_and_one_past_the_end_picks_nothing() {
        let strip = [TabId::new(), TabId::new(), TabId::new()];
        assert_eq!(tab_at(&strip, TabPosition::Number(1)), Some(strip[0]));
        assert_eq!(tab_at(&strip, TabPosition::Number(3)), Some(strip[2]));
        assert_eq!(tab_at(&strip, TabPosition::Number(4)), None);
        assert_eq!(tab_at(&strip, TabPosition::Number(0)), None);
    }

    #[test]
    fn the_last_position_picks_the_last_tab_however_many_there_are() {
        let strip = [TabId::new(), TabId::new()];
        assert_eq!(tab_at(&strip, TabPosition::Last), Some(strip[1]));
        assert_eq!(tab_at(&[], TabPosition::Last), None);
    }

    fn grid() -> (TerminalTab, [SessionId; 3]) {
        let [top_left, bottom_left, right] = [SessionId::new(), SessionId::new(), SessionId::new()];
        let column = PaneNode::split(
            SplitAxis::Vertical,
            vec![
                PaneNode::Terminal(top_left),
                PaneNode::Terminal(bottom_left),
            ],
        );
        let mut tab = TerminalTab::with_session(PathBuf::from("/w"), GroupId::new(), top_left);
        tab.root = PaneNode::split(
            SplitAxis::Horizontal,
            vec![column, PaneNode::Terminal(right)],
        );
        (tab, [top_left, bottom_left, right])
    }

    #[test]
    fn in_a_grid_split_columns_first_the_next_pane_is_the_one_to_the_right() {
        let (tab, [top_left, bottom_left, right]) = grid();
        assert_eq!(neighbouring_pane(&tab, CycleDirection::Next), Some(right));
        assert_eq!(
            neighbouring_pane(&tab, CycleDirection::Previous),
            Some(bottom_left)
        );
        let mut at_end = tab.clone();
        at_end.focused_session_id = bottom_left;
        assert_eq!(
            neighbouring_pane(&at_end, CycleDirection::Next),
            Some(top_left),
            "wraps"
        );
    }

    #[test]
    fn a_tab_of_one_pane_has_no_pane_to_move_to() {
        let only = SessionId::new();
        let tab = TerminalTab::with_session(PathBuf::from("/w"), GroupId::new(), only);
        assert_eq!(neighbouring_pane(&tab, CycleDirection::Next), None);
    }

    #[test]
    fn the_ring_shows_for_a_split_tab_or_beside_another_group() {
        assert!(!shows_focus_ring(false, 1));
        assert!(shows_focus_ring(true, 1));
        assert!(shows_focus_ring(false, 2));
    }

    #[test]
    fn a_grid_numbers_its_panes_along_the_top_row_before_the_lower_left() {
        let (tab, [top_left, bottom_left, right]) = grid();
        assert_eq!(
            numbered_panes(&tab),
            [
                (top_left, Some(1)),
                (right, Some(2)),
                (bottom_left, Some(3))
            ]
        );
        let only = SessionId::new();
        let single = TerminalTab::with_session(PathBuf::from("/w"), GroupId::new(), only);
        assert_eq!(numbered_panes(&single), [(only, None)]);
    }

    #[test]
    fn only_a_split_tabs_panes_are_numbered() {
        assert_eq!(pane_number(0, 1), None);
        assert_eq!(pane_number(1, 3), Some(2));
    }
}
