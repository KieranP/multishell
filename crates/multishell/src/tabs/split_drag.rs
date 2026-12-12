//! A divider drag between two panes or two groups: what it shows as the
//! pointer moves, and what it hands back to save once it ends.

use std::path::Path;

use multishell_core::model::tabs::{GroupId, PaneNode, TabId};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::layout::SplitAxis;
use uuid::Uuid;

use super::split_math::{MINIMUM_PANE_LENGTH, divider_middle, sizes, transferring};

/// Which split a divider belongs to: a worktree's groups, or the split at
/// `path` down a tab's pane tree.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SplitOwner {
    Groups,
    Panes { tab: TabId, path: Vec<usize> },
}

/// A split told apart by what it holds, so a pane closed mid-drag, which
/// leaves another split at the same path, starts the drag over.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitIdentity {
    pub(crate) owner: SplitOwner,
    pub(crate) axis: SplitAxis,
    pub(crate) members: Vec<Uuid>,
}

impl SplitIdentity {
    pub(crate) fn of_groups(groups: impl Iterator<Item = GroupId>) -> SplitIdentity {
        SplitIdentity {
            owner: SplitOwner::Groups,
            axis: SplitAxis::Horizontal,
            members: groups.map(|group| group.uuid()).collect(),
        }
    }

    pub(crate) fn of_panes(
        tab: TabId,
        path: Vec<usize>,
        axis: SplitAxis,
        children: &[PaneNode],
    ) -> SplitIdentity {
        SplitIdentity {
            owner: SplitOwner::Panes { tab, path },
            axis,
            members: children
                .iter()
                .flat_map(PaneNode::session_ids)
                .map(|id| id.uuid())
                .collect(),
        }
    }
}

/// What a divider's drag carries.
#[derive(Clone, Debug)]
pub(crate) struct DraggedDivider {
    pub(crate) identity: SplitIdentity,
    pub(crate) index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitDrag {
    identity: SplitIdentity,
    start: Vec<f64>,
    shown: Vec<f64>,
}

impl SplitDrag {
    /// Each move is measured from the weights the drag began with.
    pub(crate) fn begin(identity: SplitIdentity, weights: &[f64]) -> SplitDrag {
        SplitDrag {
            identity,
            start: weights.to_vec(),
            shown: weights.to_vec(),
        }
    }

    pub(crate) fn identity(&self) -> &SplitIdentity {
        &self.identity
    }

    /// The pointer at `pointer` along a split `length` long, holding the
    /// divider after `index`.
    pub(crate) fn moved(&mut self, index: usize, pointer: f64, length: f64, divider: f64) {
        let available = super::split_math::available(length, self.start.len(), divider);
        let resting = divider_middle(&sizes(&self.start, available), index, divider);
        self.shown = transferring(
            pointer - resting,
            index,
            &self.start,
            available,
            MINIMUM_PANE_LENGTH,
        );
    }

    /// What the split draws with while this drag holds it; `None` for any other.
    pub(crate) fn shown_weights(&self, identity: &SplitIdentity) -> Option<&[f64]> {
        (self.identity == *identity).then_some(self.shown.as_slice())
    }

    /// The weights to save, `None` where the drag moved nothing.
    pub(crate) fn ended(self) -> Option<(SplitIdentity, Vec<f64>)> {
        (self.shown != self.start).then_some((self.identity, self.shown))
    }

    /// The weights to save into `workspace` and the split they are for;
    /// `None` where that split has since gained, lost or swapped a member.
    pub(crate) fn ended_in(
        self,
        workspace: &SavedWorkspace,
        worktree: &Path,
    ) -> Option<(SplitOwner, Vec<f64>)> {
        let (identity, weights) = self.ended()?;
        let now = match &identity.owner {
            SplitOwner::Groups => {
                SplitIdentity::of_groups(workspace.groups_in(worktree).map(|group| group.id))
            }
            SplitOwner::Panes { tab, path } => {
                let (axis, children) = workspace.tab(*tab)?.root.split_at(path)?;
                SplitIdentity::of_panes(*tab, path.clone(), axis, children)
            }
        };
        (now == identity).then_some((identity.owner, weights))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(members: usize) -> SplitIdentity {
        SplitIdentity {
            owner: SplitOwner::Panes {
                tab: TabId::new(),
                path: Vec::new(),
            },
            axis: SplitAxis::Horizontal,
            members: (0..members).map(|_| Uuid::new_v4()).collect(),
        }
    }

    #[test]
    fn an_untouched_drag_shows_the_weights_it_began_with_and_hands_nothing_back() {
        let split = identity(2);
        let drag = SplitDrag::begin(split.clone(), &[1.0, 1.0]);
        assert_eq!(drag.shown_weights(&split), Some(&[1.0, 1.0][..]));
        assert_eq!(drag.ended(), None);
    }

    #[test]
    fn each_move_is_measured_from_the_weights_the_drag_began_with() {
        let split = identity(2);
        let mut drag = SplitDrag::begin(split.clone(), &[1.0, 1.0]);
        drag.moved(0, 403.0, 606.0, 6.0);
        drag.moved(0, 453.0, 606.0, 6.0);
        assert_eq!(drag.shown_weights(&split), Some(&[1.5, 0.5][..]));
    }

    #[test]
    fn the_end_hands_back_what_the_drag_moved() {
        let split = identity(2);
        let mut drag = SplitDrag::begin(split.clone(), &[1.0, 1.0]);
        drag.moved(0, 453.0, 606.0, 6.0);
        assert_eq!(drag.ended(), Some((split, vec![1.5, 0.5])));
    }

    #[test]
    fn a_drag_that_ends_where_it_began_hands_nothing_back() {
        let mut drag = SplitDrag::begin(identity(2), &[1.0, 1.0]);
        drag.moved(0, 453.0, 606.0, 6.0);
        drag.moved(0, 303.0, 606.0, 6.0);
        assert_eq!(drag.ended(), None);
    }

    #[test]
    fn another_split_of_as_many_panes_shows_its_own_weights() {
        let mut drag = SplitDrag::begin(identity(2), &[1.0, 1.0]);
        drag.moved(0, 453.0, 606.0, 6.0);
        assert_eq!(drag.shown_weights(&identity(2)), None);
    }

    #[test]
    fn a_drag_whose_split_has_since_changed_hands_nothing_back() {
        let worktree = std::path::PathBuf::from("/code/widgets");
        let [p, a, b, c, d] = [0; 5].map(|_| multishell_core::shared::id::SessionId::new());
        let pair = |x, y| PaneNode::Split {
            axis: SplitAxis::Vertical,
            children: vec![PaneNode::Terminal(x), PaneNode::Terminal(y)],
            weights: vec![1.0, 1.0],
        };
        let group = multishell_core::model::tabs::TabGroup::new(worktree.clone());
        let tab = multishell_core::model::tabs::TerminalTab::new(
            worktree.clone(),
            group.id,
            PaneNode::Split {
                axis: SplitAxis::Horizontal,
                children: vec![PaneNode::Terminal(p), pair(a, b), pair(c, d)],
                weights: vec![1.0, 1.0, 1.0],
            },
            a,
        );
        let mut workspace = SavedWorkspace {
            tabs: vec![tab.clone()],
            ..SavedWorkspace::default()
        };
        let (axis, children) = tab.root.split_at(&[1]).unwrap();
        let held = SplitIdentity::of_panes(tab.id, vec![1], axis, children);
        let mut drag = SplitDrag::begin(held, &[1.0, 1.0]);
        drag.moved(0, 453.0, 606.0, 6.0);
        workspace.tabs[0].root = tab.root.removing(p).unwrap();

        assert_eq!(drag.ended_in(&workspace, &worktree), None);
    }

    #[test]
    fn the_same_panes_across_the_other_axis_are_another_split() {
        let split = identity(2);
        let drag = SplitDrag::begin(split.clone(), &[1.0, 1.0]);
        let turned = SplitIdentity {
            axis: SplitAxis::Vertical,
            ..split
        };
        assert_eq!(drag.shown_weights(&turned), None);
    }
}
