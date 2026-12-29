//! Which tab, pane or group a shortcut moves to.

use multishell_core::model::tabs::{GroupId, TabId, TerminalTab};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::{CycleDirection, neighbour};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::TabPlacement;

/// A tab picked by its place in its strip, as Cmd+1 to Cmd+9 pick one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPosition {
    /// Counted from one.
    Number(usize),
    Last,
}

/// A number past the last tab picks nothing, as a browser's does.
pub(super) fn tab_at(strip: &[TabId], position: TabPosition) -> Option<TabId> {
    match position {
        TabPosition::Number(number) => number.checked_sub(1).and_then(|it| strip.get(it)),
        TabPosition::Last => strip.last(),
    }
    .copied()
}

/// Where a tab moved that many places along its strip goes, wrapping round its ends; `None`
/// where it stays.
pub(super) fn place_along(
    strip: &[TabId],
    moving: TabId,
    places: isize,
) -> Option<(TabPlacement, TabId)> {
    let from = strip.iter().position(|tab| *tab == moving)?;
    let count = isize::try_from(strip.len()).ok()?;
    let step = usize::try_from(places.rem_euclid(count)).ok()?;
    let to = (from + step) % strip.len();
    let placement = if to > from {
        TabPlacement::After
    } else {
        TabPlacement::Before
    };
    let anchor = *strip.get(to)?;
    (to != from).then_some((placement, anchor))
}

/// The pane after or before the tab's focused one, in reading order, wrapping.
pub(super) fn neighbouring_pane(tab: &TerminalTab, direction: CycleDirection) -> Option<PaneId> {
    let order = tab.root.session_ids_in_reading_order();
    neighbour(&order, direction, |id| *id == tab.focused_session_id).copied()
}

/// The group beside the worktree's focused one, wrapping.
pub(super) fn neighbouring_group(
    workspace: &SavedWorkspace,
    worktree: &WorktreeId,
    direction: CycleDirection,
) -> Option<GroupId> {
    let focused = workspace.focused_group(worktree)?.id;
    let groups: Vec<GroupId> = workspace.groups_in(worktree).map(|it| it.id).collect();
    neighbour(&groups, direction, |id| *id == focused).copied()
}

#[cfg(test)]
pub(super) mod tests {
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

    #[test]
    fn a_tab_moved_along_its_strip_wraps_round_the_ends_and_lands_past_the_tab_it_reaches() {
        let strip = [TabId::new(), TabId::new(), TabId::new()];
        let [first, second, third] = strip;
        for (moving, places, reached) in [
            (first, 1, Some((TabPlacement::After, second))),
            (first, 2, Some((TabPlacement::After, third))),
            (first, -1, Some((TabPlacement::After, third))),
            (third, 1, Some((TabPlacement::Before, first))),
            (third, -1, Some((TabPlacement::Before, second))),
            (second, 5, Some((TabPlacement::Before, first))),
            (second, 0, None),
            (second, 3, None),
            (TabId::new(), 1, None),
        ] {
            assert_eq!(place_along(&strip, moving, places), reached, "{places}");
        }
    }

    pub(in crate::tabs) fn grid() -> (TerminalTab, [PaneId; 3]) {
        let [top_left, bottom_left, right] = [PaneId::new(), PaneId::new(), PaneId::new()];
        let column = PaneNode::split(
            SplitAxis::Vertical,
            vec![
                PaneNode::Terminal(top_left),
                PaneNode::Terminal(bottom_left),
            ],
        );
        let mut tab = TerminalTab::with_session(WorktreeId::new("/w"), GroupId::new(), top_left);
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
        let mut at_end = tab;
        at_end.focused_session_id = bottom_left;
        assert_eq!(
            neighbouring_pane(&at_end, CycleDirection::Next),
            Some(top_left),
            "wraps"
        );
    }

    #[test]
    fn a_tab_of_one_pane_has_no_pane_to_move_to() {
        let only = PaneId::new();
        let tab = TerminalTab::with_session(WorktreeId::new("/w"), GroupId::new(), only);
        assert_eq!(neighbouring_pane(&tab, CycleDirection::Next), None);
    }
}
