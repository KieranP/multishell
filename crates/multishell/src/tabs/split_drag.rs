//! A divider drag between two panes or two groups: what it shows as the
//! pointer moves, and what it hands back to save once it ends.

use gpui::App;
use multishell_core::model::tabs::{GroupId, PaneSide, TabId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::layout::SplitAxis;
use uuid::Uuid;

use super::split_math::{available, transferring};
use crate::workspace_state::change;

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
        sides: &[PaneSide],
    ) -> SplitIdentity {
        SplitIdentity {
            owner: SplitOwner::Panes { tab, path },
            axis,
            members: sides
                .iter()
                .flat_map(|side| side.pane.session_ids())
                .map(|id| id.uuid())
                .collect(),
        }
    }
}

pub(crate) fn save_split_weights(
    owner: &SplitOwner,
    weights: &[f64],
    worktree: &WorktreeId,
    cx: &mut App,
) {
    change(cx, |store| match owner {
        SplitOwner::Groups => {
            store.set_group_weights(weights, worktree);
        }
        SplitOwner::Panes { tab, path } => {
            store.set_split_weights(weights, path, *tab);
        }
    });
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
    /// The workspace's own as the divider last moved. Once they change, they
    /// show in place of the drag's until it moves again.
    saved: Vec<f64>,
    shown: Option<Vec<f64>>,
}

impl SplitDrag {
    /// Each move is measured from the weights the drag began with.
    pub(crate) fn begin(identity: SplitIdentity, saved: &[f64]) -> SplitDrag {
        SplitDrag {
            identity,
            start: saved.to_vec(),
            saved: saved.to_vec(),
            shown: None,
        }
    }

    pub(crate) fn identity(&self) -> &SplitIdentity {
        &self.identity
    }

    /// The divider after `index` held `translation` points from where it was
    /// pressed, along a split `length` long.
    pub(crate) fn moved(
        &mut self,
        index: usize,
        translation: f64,
        length: f64,
        divider: f64,
        saved: &[f64],
    ) {
        if self.saved != saved {
            self.saved = saved.to_vec();
            self.shown = None;
        }
        let updated = transferring(
            translation,
            index,
            &self.start,
            available(length, self.start.len(), divider),
        );
        if self.shown.as_ref().unwrap_or(&self.start) != &updated {
            self.shown = Some(updated);
        }
    }

    /// What the split draws with while this drag holds it, `saved` being its
    /// own; `None` for those.
    pub(crate) fn shown_weights(&self, identity: &SplitIdentity, saved: &[f64]) -> Option<&[f64]> {
        let shown = self.shown.as_deref()?;
        (self.identity == *identity && self.saved == saved).then_some(shown)
    }

    /// The weights to save into `workspace` and the split they are for; `None` where
    /// they are its own, or it has since gained, lost or swapped a member.
    pub(crate) fn ended_in(
        self,
        workspace: &SavedWorkspace,
        worktree: &WorktreeId,
    ) -> Option<(SplitOwner, Vec<f64>)> {
        let (identity, saved) = match &self.identity.owner {
            SplitOwner::Groups => {
                let groups = || workspace.groups_in(worktree);
                (
                    SplitIdentity::of_groups(groups().map(|group| group.id)),
                    groups().map(|group| group.weight).collect::<Vec<f64>>(),
                )
            }
            SplitOwner::Panes { tab, path } => {
                let root = &workspace.tab(*tab)?.root;
                let (axis, children) = root.split_at(path)?;
                (
                    SplitIdentity::of_panes(*tab, path.clone(), axis, children),
                    root.weights_at(path)?,
                )
            }
        };
        let weights = self.shown_weights(&identity, &saved)?.to_vec();
        (weights != saved).then_some((self.identity.owner, weights))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_core::model::tabs::{PaneNode, TabGroup, TerminalTab};
    use multishell_core::shared::id::PaneId;

    use super::*;

    const EVEN: [f64; 2] = [1.0, 1.0];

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

    fn pull(drag: &mut SplitDrag, translation: f64, saved: &[f64]) {
        drag.moved(0, translation, 606.0, 6.0, saved);
    }

    fn two_groups(weights: [f64; 2]) -> (SavedWorkspace, PathBuf, SplitIdentity) {
        let worktree = WorktreeId::new("/code/widgets");
        let groups = weights.map(|weight| {
            let mut group = TabGroup::new(worktree.clone());
            group.weight = weight;
            group
        });
        let identity = SplitIdentity::of_groups(groups.iter().map(|group| group.id));
        let workspace = SavedWorkspace {
            tab_groups: groups.to_vec(),
            ..SavedWorkspace::default()
        };
        (workspace, worktree.to_path_buf(), identity)
    }

    #[test]
    fn an_untouched_drag_shows_the_splits_own_weights_and_hands_nothing_back() {
        let (workspace, worktree, split) = two_groups(EVEN);
        let drag = SplitDrag::begin(split.clone(), &EVEN);
        assert_eq!(drag.shown_weights(&split, &EVEN), None);
        assert_eq!(drag.ended_in(&workspace, &WorktreeId::new(&worktree)), None);
    }

    #[test]
    fn each_move_is_measured_from_the_weights_the_drag_began_with() {
        let split = identity(2);
        let mut drag = SplitDrag::begin(split.clone(), &EVEN);
        pull(&mut drag, 100.0, &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        assert_eq!(drag.shown_weights(&split, &EVEN), Some(&[1.5, 0.5][..]));
    }

    #[test]
    fn the_end_hands_back_what_the_drag_moved() {
        let (workspace, worktree, split) = two_groups(EVEN);
        let mut drag = SplitDrag::begin(split, &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        assert_eq!(
            drag.ended_in(&workspace, &WorktreeId::new(&worktree)),
            Some((SplitOwner::Groups, vec![1.5, 0.5]))
        );
    }

    #[test]
    fn a_drag_that_ends_where_it_began_hands_nothing_back() {
        let (workspace, worktree, split) = two_groups(EVEN);
        let mut drag = SplitDrag::begin(split, &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        pull(&mut drag, 0.0, &EVEN);
        assert_eq!(drag.ended_in(&workspace, &WorktreeId::new(&worktree)), None);
    }

    #[test]
    fn weights_changed_under_a_drag_replace_what_it_showed_but_not_where_it_began() {
        let changed = [2.0, 1.0];
        let (workspace, worktree, split) = two_groups(changed);
        let mut drag = SplitDrag::begin(split.clone(), &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        assert_eq!(drag.shown_weights(&split, &changed), None);
        assert_eq!(
            drag.clone()
                .ended_in(&workspace, &WorktreeId::new(&worktree)),
            None
        );

        pull(&mut drag, 75.0, &changed);
        assert_eq!(
            drag.shown_weights(&split, &changed),
            Some(&[1.25, 0.75][..])
        );
        assert_eq!(
            drag.ended_in(&workspace, &WorktreeId::new(&worktree)),
            Some((SplitOwner::Groups, vec![1.25, 0.75]))
        );
    }

    #[test]
    fn another_split_of_as_many_panes_shows_its_own_weights() {
        let mut drag = SplitDrag::begin(identity(2), &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        assert_eq!(drag.shown_weights(&identity(2), &EVEN), None);
    }

    #[test]
    fn a_drag_whose_split_has_since_changed_hands_nothing_back() {
        let worktree = WorktreeId::new("/code/widgets");
        let [p, a, b, c, d] = [0; 5].map(|_| PaneId::new());
        let pair = |x, y| {
            let panes = vec![PaneNode::Terminal(x), PaneNode::Terminal(y)];
            PaneNode::split(SplitAxis::Vertical, panes)
        };
        let group = TabGroup::new(worktree.clone());
        let tab = TerminalTab::new(
            worktree.clone(),
            group.id,
            PaneNode::split(
                SplitAxis::Horizontal,
                vec![PaneNode::Terminal(p), pair(a, b), pair(c, d)],
            ),
            a,
        );
        let mut workspace = SavedWorkspace {
            tabs: vec![tab.clone()],
            ..SavedWorkspace::default()
        };
        let (axis, sides) = tab.root.split_at(&[1]).unwrap();
        let held = SplitIdentity::of_panes(tab.id, vec![1], axis, sides);
        let mut drag = SplitDrag::begin(held, &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        assert!(drag.clone().ended_in(&workspace, &worktree).is_some());
        workspace.tabs[0].root = tab.root.removing(p).unwrap();

        assert_eq!(drag.ended_in(&workspace, &worktree), None);
    }

    #[test]
    fn the_same_panes_across_the_other_axis_are_another_split() {
        let split = identity(2);
        let mut drag = SplitDrag::begin(split.clone(), &EVEN);
        pull(&mut drag, 150.0, &EVEN);
        let turned = SplitIdentity {
            axis: SplitAxis::Vertical,
            ..split
        };
        assert_eq!(drag.shown_weights(&turned, &EVEN), None);
    }
}
