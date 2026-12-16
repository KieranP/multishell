//! What lies to each side of a pane: the pane a step that way lands on, and
//! the divider a push that way moves.

use super::pane_tree::{PaneFrame, PaneNode};
use crate::shared::id::SessionId;
use crate::shared::layout::{SplitAxis, aligned_weights};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneDirection {
    Left,
    Right,
    Up,
    Down,
}

impl PaneDirection {
    pub fn axis(self) -> SplitAxis {
        match self {
            Self::Left | Self::Right => SplitAxis::Horizontal,
            Self::Up | Self::Down => SplitAxis::Vertical,
        }
    }

    pub fn is_forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// One divider of the split at `path` down a tab's pane tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DividerPlace {
    pub path: Vec<usize>,
    /// The child it comes after.
    pub index: usize,
}

/// One column's thirds and another's halves sum differently in the last bits.
const ROUNDING: f64 = 1e-6;

impl PaneNode {
    /// The pane beside `session` that way: the nearest that shares some of
    /// its edge, the first in reading order of several. `None` at the tab's edge.
    pub fn pane_beside(&self, session: SessionId, direction: PaneDirection) -> Option<SessionId> {
        let frames = self.frames();
        let (_, from) = frames.iter().find(|(id, _)| *id == session)?;
        let from = *from;
        let beside = |id: SessionId| {
            let (_, frame) = frames.iter().find(|(other, _)| *other == id)?;
            let gap = gap_toward(direction, from, *frame);
            (gap > -ROUNDING && shares_edge(direction, from, *frame)).then_some((id, gap))
        };
        let mut nearest: Option<(SessionId, f64)> = None;
        let candidates = self.session_ids_in_reading_order();
        for (id, gap) in candidates.into_iter().filter_map(beside) {
            if nearest.is_none_or(|(_, least)| gap < least - ROUNDING) {
                nearest = Some((id, gap));
            }
        }
        nearest.map(|(id, _)| id)
    }

    /// The divider of the closest split along `axis` that `session` is in:
    /// the one after its side, or before it where its side is the last.
    pub fn divider_by(&self, session: SessionId, axis: SplitAxis) -> Option<DividerPlace> {
        let PaneNode::Split {
            axis: own_axis,
            children,
            ..
        } = self
        else {
            return None;
        };
        let side = children.iter().position(|child| child.contains(session))?;
        if let Some(mut inner) = children[side].divider_by(session, axis) {
            inner.path.insert(0, side);
            return Some(inner);
        }
        let last_divider = children.len().checked_sub(2)?;
        (*own_axis == axis).then(|| DividerPlace {
            path: Vec::new(),
            index: side.min(last_divider),
        })
    }

    /// The shares of the split at `path`, one a side.
    pub fn weights_at(&self, path: &[usize]) -> Option<Vec<f64>> {
        let PaneNode::Split {
            children, weights, ..
        } = self
        else {
            return None;
        };
        match path {
            [] => Some(aligned_weights(weights, children.len())),
            [side, rest @ ..] => children.get(*side)?.weights_at(rest),
        }
    }

    /// Every split's way down the tree, with how many sides it has.
    pub fn splits(&self) -> Vec<(Vec<usize>, usize)> {
        let PaneNode::Split { children, .. } = self else {
            return Vec::new();
        };
        let mut splits = vec![(Vec::new(), children.len())];
        for (index, child) in children.iter().enumerate() {
            splits.extend(child.splits().into_iter().map(|(mut path, count)| {
                path.insert(0, index);
                (path, count)
            }));
        }
        splits
    }
}

fn gap_toward(direction: PaneDirection, from: PaneFrame, to: PaneFrame) -> f64 {
    match direction {
        PaneDirection::Left => from.x - (to.x + to.width),
        PaneDirection::Right => to.x - (from.x + from.width),
        PaneDirection::Up => from.y - (to.y + to.height),
        PaneDirection::Down => to.y - (from.y + from.height),
    }
}

fn shares_edge(direction: PaneDirection, one: PaneFrame, other: PaneFrame) -> bool {
    let overlap = match direction.axis() {
        SplitAxis::Horizontal => {
            (one.y + one.height).min(other.y + other.height) - one.y.max(other.y)
        }
        SplitAxis::Vertical => (one.x + one.width).min(other.x + other.width) - one.x.max(other.x),
    };
    overlap > ROUNDING
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(panes: &[SessionId]) -> PaneNode {
        split(SplitAxis::Vertical, panes)
    }

    fn split(axis: SplitAxis, panes: &[SessionId]) -> PaneNode {
        let panes = panes.iter().map(|id| PaneNode::Terminal(*id));
        PaneNode::split(axis, panes.collect())
    }

    fn ids<const COUNT: usize>() -> [SessionId; COUNT] {
        [(); COUNT].map(|()| SessionId::new())
    }

    #[test]
    fn a_step_lands_on_the_nearest_pane_sharing_the_edge_and_never_wraps() {
        let [a, b, c, d, e] = ids();
        let tree = PaneNode::split(
            SplitAxis::Horizontal,
            vec![PaneNode::Terminal(a), column(&[b, c, d]), column(&[e])],
        );
        for (from, direction, to) in [
            (a, PaneDirection::Right, Some(b)),
            (a, PaneDirection::Left, None),
            (a, PaneDirection::Up, None),
            (c, PaneDirection::Up, Some(b)),
            (c, PaneDirection::Down, Some(d)),
            (d, PaneDirection::Down, None),
            (d, PaneDirection::Left, Some(a)),
            (d, PaneDirection::Right, Some(e)),
            (e, PaneDirection::Left, Some(b)),
            (e, PaneDirection::Right, None),
        ] {
            assert_eq!(tree.pane_beside(from, direction), to, "{direction:?}");
        }
    }

    #[test]
    fn a_step_goes_by_where_the_dividers_stand() {
        let [a, b, c, d] = ids();
        let tree = PaneNode::split(
            SplitAxis::Horizontal,
            vec![column(&[a, b]), column(&[c, d])],
        )
        .setting_weights(&[1.0, 3.0], &[0])
        .setting_weights(&[3.0, 1.0], &[1]);
        assert_eq!(tree.pane_beside(b, PaneDirection::Right), Some(c));
        assert_eq!(tree.pane_beside(d, PaneDirection::Left), Some(b));
    }

    #[test]
    fn a_push_moves_the_closest_divider_along_its_axis() {
        let [a, b, c, d] = ids();
        let row = split(SplitAxis::Horizontal, &[b, c]);
        let tree = PaneNode::split(
            SplitAxis::Horizontal,
            vec![
                PaneNode::Terminal(a),
                PaneNode::split(SplitAxis::Vertical, vec![row, PaneNode::Terminal(d)]),
            ],
        );
        let at = |path: &[usize], index| {
            let path = path.to_vec();
            Some(DividerPlace { path, index })
        };
        assert_eq!(tree.divider_by(a, SplitAxis::Horizontal), at(&[], 0));
        assert_eq!(tree.divider_by(a, SplitAxis::Vertical), None);
        assert_eq!(tree.divider_by(b, SplitAxis::Horizontal), at(&[1, 0], 0));
        assert_eq!(tree.divider_by(c, SplitAxis::Horizontal), at(&[1, 0], 0));
        assert_eq!(tree.divider_by(c, SplitAxis::Vertical), at(&[1], 0));
        assert_eq!(tree.divider_by(d, SplitAxis::Horizontal), at(&[], 0));
        assert_eq!(tree.splits(), [(vec![], 2), (vec![1], 2), (vec![1, 0], 2)]);
        let pushed = tree.setting_weights(&[3.0, 1.0], &[1, 0]);
        assert_eq!(pushed.weights_at(&[1, 0]), Some(vec![3.0, 1.0]));
        assert_eq!(pushed.weights_at(&[0]), None);
    }

    #[test]
    fn a_middle_pane_pushes_the_divider_after_it() {
        let [a, b, c] = ids();
        let tree = split(SplitAxis::Horizontal, &[a, b, c]);
        let index = |pane| tree.divider_by(pane, SplitAxis::Horizontal).unwrap().index;
        assert_eq!([a, b, c].map(index), [0, 1, 1]);
    }
}
