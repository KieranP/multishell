//! What a tab drag is doing across one worktree's groups, read from the drop
//! targets as the pointer comes and goes. See tabs-and-groups/groups-and-dragging.md.

use multishell_core::model::worktree::WorktreeId;

use multishell_core::model::tabs::{GroupId, TabId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::layout::TabPlacement;

/// How wide each band down a group's edge is, which a tab dropped on makes a
/// group of its own.
pub(crate) const DROP_BAND_WIDTH: f32 = 74.0;
pub(crate) const BAND_OPACITY: f32 = 0.14;
pub(crate) const LIT_BAND_OPACITY: f32 = 0.3;
pub(crate) const BAND_EDGE_OPACITY: f32 = 0.5;
pub(crate) const LIT_BAND_EDGE_OPACITY: f32 = 0.9;
pub(crate) const BAND_GLYPH_OPACITY: f32 = 0.7;
pub(crate) const BAND_GLYPH_SIZE: f32 = 15.0;
/// A tab moving along its own strip, so it reads as in the air.
const SHUFFLING_OPACITY: f32 = 0.55;
/// A tab held over another strip or a group's area.
const LIFTED_OPACITY: f32 = 0.3;

/// What a tab drag carries.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraggedTab(pub(crate) TabId);

/// Where a dragged tab would land in a strip: on a tab, and which side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Insertion {
    pub(crate) tab: TabId,
    pub(crate) placement: TabPlacement,
}

/// Where a dragged tab would make a group: beside this one, on this side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Band {
    pub(crate) group: GroupId,
    pub(crate) placement: TabPlacement,
}

/// The tabs either side of the dragged one as its drag began, nearest first.
/// A shuffle moves only the dragged tab, so the rest still say where it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TabHome {
    earlier: Vec<TabId>,
    later: Vec<TabId>,
}

impl TabHome {
    pub(crate) fn in_strip(strip: &[TabId], id: TabId) -> TabHome {
        let Some(index) = strip.iter().position(|it| *it == id) else {
            return TabHome::default();
        };
        TabHome {
            earlier: strip[..index].iter().rev().copied().collect(),
            later: strip[index + 1..].to_vec(),
        }
    }

    /// The move that puts the tab back between the neighbours it had, past
    /// any that are no longer in `strip`.
    pub(crate) fn way_back(&self, strip: &[TabId]) -> Option<(TabPlacement, TabId)> {
        let is_there = |other: &&TabId| strip.contains(other);
        if let Some(next) = self.later.iter().find(is_there) {
            return Some((TabPlacement::Before, *next));
        }
        self.earlier
            .iter()
            .find(is_there)
            .map(|previous| (TabPlacement::After, *previous))
    }
}

/// The strip once `moving` is beside `anchor`, as `WorkspaceStore::move_tab` leaves
/// it; `None` where nothing moves, which a drag would otherwise save on every event.
pub(crate) fn shuffled_order(
    strip: &[TabId],
    moving: TabId,
    placement: TabPlacement,
    anchor: TabId,
) -> Option<Vec<TabId>> {
    let mut shuffled = strip.to_vec();
    let from = shuffled.iter().position(|it| *it == moving)?;
    shuffled.remove(from);
    let beside = shuffled.iter().position(|it| *it == anchor)?;
    let slot = match placement {
        TabPlacement::Before => beside,
        TabPlacement::After => beside + 1,
    };
    shuffled.insert(slot, moving);
    (shuffled != strip).then_some(shuffled)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TabLook {
    Resting,
    Shuffling,
    Lifted,
}

impl TabLook {
    pub(crate) fn opacity(self) -> f32 {
        match self {
            TabLook::Resting => 1.0,
            TabLook::Shuffling => SHUFFLING_OPACITY,
            TabLook::Lifted => LIFTED_OPACITY,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TabDragState {
    pub(crate) tab: Option<TabId>,
    pub(crate) home: TabHome,
    /// The tab under the pointer in any strip, for its line in another group's.
    pub(crate) insertion: Option<Insertion>,
    /// The group whose body the pointer is over, which draws its bands.
    pub(crate) hovered_group: Option<GroupId>,
    /// The band under the pointer, lit while it is.
    pub(crate) band: Option<Band>,
}

impl TabDragState {
    pub(crate) fn begin(tab: TabId, home: TabHome) -> TabDragState {
        TabDragState {
            tab: Some(tab),
            home,
            ..TabDragState::default()
        }
    }

    /// Over something that would take the tab, which is what marks it.
    fn is_engaged(&self) -> bool {
        self.insertion.is_some() || self.hovered_group.is_some() || self.band.is_some()
    }

    pub(crate) fn shows_bands(&self, group: GroupId) -> bool {
        self.hovered_group == Some(group) || self.band.is_some_and(|band| band.group == group)
    }

    /// Whether the tab in the air is one of this strip's, which then moves
    /// as the pointer goes rather than being marked by a line.
    pub(crate) fn is_shuffling(&self, strip: &[TabId]) -> bool {
        self.tab.is_some_and(|tab| strip.contains(&tab))
    }

    pub(crate) fn look(&self, id: TabId, is_shuffling: bool) -> TabLook {
        if self.tab != Some(id) || !self.is_engaged() {
            TabLook::Resting
        } else if is_shuffling {
            TabLook::Shuffling
        } else {
            TabLook::Lifted
        }
    }

    /// The side of this tab the insertion line goes, `None` for none.
    pub(crate) fn insertion_placement(
        &self,
        id: TabId,
        is_shuffling: bool,
    ) -> Option<TabPlacement> {
        let insertion = self.insertion.filter(|it| it.tab == id)?;
        (self.tab.is_some() && !is_shuffling).then_some(insertion.placement)
    }
}

/// Whether a terminal tab dropped on a worktree's row moves there: never to its
/// own worktree, from or to one mid-stage, or across hosts.
pub(crate) fn worktree_takes_dragged_tab(
    workspace: &SavedWorkspace,
    tab: TabId,
    worktree: &WorktreeId,
    is_busy: impl Fn(&WorktreeId) -> bool,
) -> bool {
    let Some(tab) = workspace.tab(tab) else {
        return false;
    };
    let (from, to) = (
        workspace.host_of(&tab.worktree_id),
        workspace.host_of(worktree),
    );
    tab.worktree_id != *worktree
        && to.is_some()
        && from == to
        && !is_busy(&tab.worktree_id)
        && !is_busy(worktree)
}

/// The band under a pointer `x` points into a group's body `width` wide,
/// `None` in its middle.
pub(crate) fn band_at(x: f32, width: f32) -> Option<TabPlacement> {
    if !(0.0..=width).contains(&x) {
        None
    } else if x < DROP_BAND_WIDTH {
        Some(TabPlacement::Before)
    } else if x > width - DROP_BAND_WIDTH {
        Some(TabPlacement::After)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {

    use multishell_core::model::project::Project;
    use multishell_core::model::tabs::TerminalTab;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::shared::id::PaneId;
    use std::path::Path;

    use super::*;

    fn tabs<const N: usize>() -> [TabId; N] {
        std::array::from_fn(|_| TabId::new())
    }

    #[test]
    fn a_drag_is_only_engaged_while_it_is_over_a_target() {
        let [tab] = tabs();
        let mut drag = TabDragState::begin(tab, TabHome::default());
        assert!(!drag.is_engaged());
        drag.hovered_group = Some(GroupId::new());
        assert!(drag.is_engaged());
        drag.hovered_group = None;
        drag.insertion = Some(Insertion {
            tab,
            placement: TabPlacement::After,
        });
        assert!(drag.is_engaged());
    }

    #[test]
    fn a_group_shows_its_bands_from_either_the_area_or_the_bands() {
        let (group, other) = (GroupId::new(), GroupId::new());
        let mut drag = TabDragState::begin(TabId::new(), TabHome::default());
        drag.hovered_group = Some(group);
        assert!(drag.shows_bands(group));
        assert!(!drag.shows_bands(other));
        drag.hovered_group = None;
        drag.band = Some(Band {
            group: other,
            placement: TabPlacement::Before,
        });
        assert!(drag.shows_bands(other));
    }

    #[test]
    fn a_held_tab_looks_shuffled_in_its_own_strip_and_lifted_from_another() {
        let [held, other] = tabs();
        let mut drag = TabDragState::begin(held, TabHome::default());
        assert_eq!(drag.look(held, true), TabLook::Resting, "over nothing");
        drag.hovered_group = Some(GroupId::new());
        assert_eq!(drag.look(held, true), TabLook::Shuffling);
        assert_eq!(drag.look(held, false), TabLook::Lifted);
        assert_eq!(drag.look(other, false), TabLook::Resting);
        assert!(drag.is_shuffling(&[other, held]));
        assert!(!drag.is_shuffling(&[other]));
    }

    #[test]
    fn the_insertion_line_is_drawn_on_the_tab_under_the_pointer_unless_its_strip_shuffles() {
        let [held, under, other] = tabs();
        let mut drag = TabDragState::begin(held, TabHome::default());
        drag.insertion = Some(Insertion {
            tab: under,
            placement: TabPlacement::Before,
        });
        assert_eq!(
            drag.insertion_placement(under, false),
            Some(TabPlacement::Before)
        );
        assert_eq!(drag.insertion_placement(under, true), None);
        assert_eq!(drag.insertion_placement(other, false), None);
    }

    #[test]
    fn passing_a_neighbour_reorders_the_strip() {
        let [a, b, c] = tabs();
        let order = [a, b, c];
        for (moving, placement, anchor, after) in [
            (a, TabPlacement::After, b, [b, a, c]),
            (c, TabPlacement::Before, a, [c, a, b]),
            (b, TabPlacement::After, c, [a, c, b]),
        ] {
            let shuffled = shuffled_order(&order, moving, placement, anchor);
            assert_eq!(shuffled, Some(after.to_vec()));
        }
    }

    #[test]
    fn a_tab_already_there_over_itself_or_from_another_strip_moves_nothing() {
        let [a, b, c, gone] = tabs();
        for (moving, placement, anchor) in [
            (a, TabPlacement::Before, b),
            (b, TabPlacement::After, a),
            (c, TabPlacement::After, b),
            (a, TabPlacement::Before, a),
            (a, TabPlacement::After, a),
            (gone, TabPlacement::After, a),
            (a, TabPlacement::After, gone),
        ] {
            assert_eq!(shuffled_order(&[a, b, c], moving, placement, anchor), None);
        }
        assert_eq!(shuffled_order(&[], a, TabPlacement::After, b), None);
    }

    #[test]
    fn a_tab_put_back_returns_between_its_old_neighbours_past_any_that_left() {
        let [a, b, c, d] = tabs();
        let home = TabHome::in_strip(&[a, b, c, d], b);
        assert_eq!(
            home.way_back(&[b, a, c, d]),
            Some((TabPlacement::Before, c))
        );
        assert_eq!(home.way_back(&[b, a, d]), Some((TabPlacement::Before, d)));
        assert_eq!(home.way_back(&[b, a]), Some((TabPlacement::After, a)));
        assert_eq!(home.way_back(&[b]), None);
    }

    fn two_worktrees(second_host: Option<&str>) -> (SavedWorkspace, TabId, WorktreeId, WorktreeId) {
        let local = Project::new(Path::new("/repos/local"));
        let mut other = Project::new(Path::new("/repos/other"));
        other.host = second_host.map(str::to_owned);
        let here = Worktree::new(local.folder(), local.id().clone(), "a".to_owned());
        let there = Worktree::new(other.folder(), other.id().clone(), "b".to_owned());
        let (here_id, there_id) = (here.id().clone(), there.id().clone());
        let tab = TerminalTab::with_session(here_id.clone(), GroupId::new(), PaneId::new());
        let id = tab.id;
        let workspace = SavedWorkspace {
            projects: vec![local, other],
            worktrees: vec![here, there],
            tabs: vec![tab],
            ..SavedWorkspace::default()
        };
        (workspace, id, here_id, there_id)
    }

    #[test]
    fn a_worktree_row_takes_a_tab_from_another_worktree_on_the_same_host() {
        let (workspace, tab, here, there) = two_worktrees(None);
        assert!(worktree_takes_dragged_tab(&workspace, tab, &there, |_| {
            false
        }));
        assert!(!worktree_takes_dragged_tab(&workspace, tab, &here, |_| {
            false
        }));
        assert!(!worktree_takes_dragged_tab(
            &workspace,
            tab,
            &WorktreeId::new("/gone"),
            |_| false
        ));
        assert!(!worktree_takes_dragged_tab(
            &workspace,
            TabId::new(),
            &there,
            |_| false
        ));
    }

    #[test]
    fn a_worktree_row_refuses_a_tab_while_either_worktree_is_mid_stage() {
        let (workspace, tab, here, there) = two_worktrees(None);
        assert!(!worktree_takes_dragged_tab(
            &workspace,
            tab,
            &there,
            |it| *it == there
        ));
        assert!(!worktree_takes_dragged_tab(
            &workspace,
            tab,
            &there,
            |it| *it == here
        ));
    }

    #[test]
    fn a_worktree_row_on_another_host_refuses_a_tab() {
        let (workspace, tab, _, there) = two_worktrees(Some("build-box"));
        assert!(!worktree_takes_dragged_tab(&workspace, tab, &there, |_| {
            false
        }));
    }

    #[test]
    fn a_band_runs_down_each_edge_and_the_middle_takes_none() {
        assert_eq!(band_at(10.0, 400.0), Some(TabPlacement::Before));
        assert_eq!(band_at(390.0, 400.0), Some(TabPlacement::After));
        assert_eq!(band_at(200.0, 400.0), None);
        assert_eq!(band_at(-1.0, 400.0), None);
    }
}
