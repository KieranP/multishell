//! The arrangement of terminals inside one tab: a leaf per terminal, a split
//! per divider, with the weights a divider drag writes back.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::shared::id::SessionId;
use crate::shared::layout::{SplitAxis, aligned_weights, all_weights_usable, equal_weights};

/// Where a pane is in its tab, as shares of the tab's width and height.
#[derive(Clone, Copy, Debug)]
pub(super) struct PaneFrame {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PaneNode {
    Terminal(SessionId),
    Split {
        axis: SplitAxis,
        children: Vec<PaneNode>,
        weights: Vec<f64>,
    },
}

impl PaneNode {
    /// A split sharing its room equally.
    pub fn split(axis: SplitAxis, children: Vec<PaneNode>) -> PaneNode {
        let weights = equal_weights(children.len());
        PaneNode::Split {
            axis,
            children,
            weights,
        }
    }

    /// Every terminal in display order.
    pub fn session_ids(&self) -> Vec<SessionId> {
        let mut ids = Vec::new();
        self.collect_session_ids(&mut ids);
        ids
    }

    fn collect_session_ids(&self, into: &mut Vec<SessionId>) {
        match self {
            PaneNode::Terminal(id) => into.push(*id),
            PaneNode::Split { children, .. } => {
                for child in children {
                    child.collect_session_ids(into);
                }
            }
        }
    }

    pub fn contains(&self, session: SessionId) -> bool {
        match self {
            PaneNode::Terminal(id) => *id == session,
            PaneNode::Split { children, .. } => children.iter().any(|it| it.contains(session)),
        }
    }

    pub fn is_leaf(&self) -> bool {
        matches!(self, PaneNode::Terminal(_))
    }

    /// Drops one terminal, collapsing a split left with a single child.
    /// `None` when nothing is left.
    pub fn removing(&self, session: SessionId) -> Option<PaneNode> {
        self.pruning(&mut |id| id == session)
    }

    /// Splits the terminal `target` in half for `added`. The enclosing split's
    /// own axis adds a sibling, as tmux does; another axis nests.
    pub fn splitting(&self, target: SessionId, added: SessionId, axis: SplitAxis) -> PaneNode {
        match self {
            PaneNode::Terminal(id) if *id == target => PaneNode::split(
                axis,
                vec![PaneNode::Terminal(target), PaneNode::Terminal(added)],
            ),
            PaneNode::Terminal(_) => self.clone(),
            PaneNode::Split {
                axis: own_axis,
                children,
                weights,
            } => {
                let index = children
                    .iter()
                    .position(|child| *child == PaneNode::Terminal(target));
                if let (true, Some(index)) = (*own_axis == axis, index) {
                    let mut children = children.clone();
                    let mut weights = aligned_weights(weights, children.len());
                    children.insert(index + 1, PaneNode::Terminal(added));
                    weights[index] /= 2.0;
                    weights.insert(index + 1, weights[index]);
                    return PaneNode::Split {
                        axis: *own_axis,
                        children,
                        weights,
                    };
                }
                PaneNode::Split {
                    axis: *own_axis,
                    children: children
                        .iter()
                        .map(|child| child.splitting(target, added, axis))
                        .collect(),
                    weights: weights.clone(),
                }
            }
        }
    }

    /// The same tree with `replacement` in `target`'s place.
    pub fn replacing(&self, target: SessionId, replacement: SessionId) -> PaneNode {
        match self {
            PaneNode::Terminal(id) if *id == target => PaneNode::Terminal(replacement),
            PaneNode::Terminal(_) => self.clone(),
            PaneNode::Split {
                axis,
                children,
                weights,
            } => PaneNode::Split {
                axis: *axis,
                children: children
                    .iter()
                    .map(|child| child.replacing(target, replacement))
                    .collect(),
                weights: weights.clone(),
            },
        }
    }

    /// The split at `path`, each step a child's index from this node down;
    /// `None` where a pane or nothing is.
    pub fn split_at(&self, path: &[usize]) -> Option<(SplitAxis, &[PaneNode])> {
        let PaneNode::Split { axis, children, .. } = self else {
            return None;
        };
        match path.split_first() {
            None => Some((*axis, children)),
            Some((head, rest)) => children.get(*head)?.split_at(rest),
        }
    }

    /// The same tree with the weights of the split at `path` replaced; one
    /// that does not line up with its children changes nothing.
    pub fn setting_weights(&self, new_weights: &[f64], path: &[usize]) -> PaneNode {
        let PaneNode::Split {
            axis,
            children,
            weights,
        } = self
        else {
            return self.clone();
        };
        let Some((head, rest)) = path.split_first() else {
            if new_weights.len() != children.len() {
                return self.clone();
            }
            return PaneNode::Split {
                axis: *axis,
                children: children.clone(),
                weights: new_weights.to_vec(),
            };
        };
        if *head >= children.len() {
            return self.clone();
        }
        let mut children = children.clone();
        children[*head] = children[*head].setting_weights(new_weights, rest);
        PaneNode::Split {
            axis: *axis,
            children,
            weights: weights.clone(),
        }
    }

    /// The pane beside `session` in its own split, which grows into its room
    /// when it closes: the one before it, else the one after.
    pub fn neighbour(&self, session: SessionId) -> Option<SessionId> {
        let PaneNode::Split { children, .. } = self else {
            return None;
        };
        let index = children.iter().position(|child| child.contains(session))?;
        if children[index] != PaneNode::Terminal(session) {
            return children[index].neighbour(session);
        }
        if index > 0 {
            return children[index - 1].session_ids().last().copied();
        }
        children
            .get(1)
            .and_then(|next| next.session_ids().first().copied())
    }

    /// Top to bottom, then left to right, by each pane's top-left corner: the
    /// tree's own order puts a column's lower pane before the next column's top.
    pub fn session_ids_in_reading_order(&self) -> Vec<SessionId> {
        let mut frames = self.frames();
        // Rounded: one column's thirds and another's halves sum differently in the last bits.
        let rounded = |value: f64| (value * 1_000_000.0).round();
        frames.sort_by(|a, b| {
            (rounded(a.1.y), rounded(a.1.x))
                .partial_cmp(&(rounded(b.1.y), rounded(b.1.x)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        frames.into_iter().map(|(id, _)| id).collect()
    }

    pub(super) fn frames(&self) -> Vec<(SessionId, PaneFrame)> {
        let mut frames = Vec::new();
        let whole_tab = PaneFrame {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
        self.collect_frames(whole_tab, &mut frames);
        frames
    }

    fn collect_frames(&self, frame: PaneFrame, into: &mut Vec<(SessionId, PaneFrame)>) {
        match self {
            PaneNode::Terminal(id) => into.push((*id, frame)),
            PaneNode::Split {
                axis,
                children,
                weights,
            } => {
                let total: f64 = if weights.len() == children.len() {
                    weights.iter().sum()
                } else {
                    0.0
                };
                let mut offset = 0.0;
                for (index, child) in children.iter().enumerate() {
                    let share = if total > 0.0 {
                        weights[index] / total
                    } else {
                        1.0 / children.len() as f64
                    };
                    let child_frame = match axis {
                        SplitAxis::Horizontal => PaneFrame {
                            x: frame.x + offset * frame.width,
                            width: share * frame.width,
                            ..frame
                        },
                        SplitAxis::Vertical => PaneFrame {
                            y: frame.y + offset * frame.height,
                            height: share * frame.height,
                            ..frame
                        },
                    };
                    child.collect_frames(child_frame, into);
                    offset += share;
                }
            }
        }
    }

    /// Drops every terminal `should_drop` names, in display order, collapsing
    /// the splits that leaves. `None` when nothing is left.
    pub(crate) fn pruning(
        &self,
        should_drop: &mut impl FnMut(SessionId) -> bool,
    ) -> Option<PaneNode> {
        match self {
            PaneNode::Terminal(id) => (!should_drop(*id)).then_some(self.clone()),
            PaneNode::Split {
                axis,
                children,
                weights,
            } => {
                let aligned = aligned_weights(weights, children.len());
                let mut survivors = Vec::new();
                let mut surviving_weights = Vec::new();
                for (child, weight) in children.iter().zip(aligned) {
                    if let Some(kept) = child.pruning(should_drop) {
                        survivors.push(kept);
                        surviving_weights.push(weight);
                    }
                }
                match survivors.len() {
                    0 => None,
                    1 => survivors.pop(),
                    _ => Some(PaneNode::Split {
                        axis: *axis,
                        children: survivors,
                        weights: surviving_weights,
                    }),
                }
            }
        }
    }
}

/// Written as Swift's synthesized enum coding wrote it:
/// `{"terminal":{"_0":id}}` and `{"split":{"axis","children","weights"}}`.
impl Serialize for PaneNode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            PaneNode::Terminal(id) => {
                map.serialize_entry("terminal", &TerminalCase { id: *id })?;
            }
            PaneNode::Split {
                axis,
                children,
                weights,
            } => {
                let case = SplitCaseRef {
                    axis: *axis,
                    children,
                    weights,
                };
                map.serialize_entry("split", &case)?;
            }
        }
        map.end()
    }
}

#[derive(Serialize, Deserialize)]
struct TerminalCase {
    #[serde(rename = "_0")]
    id: SessionId,
}

#[derive(Serialize)]
struct SplitCaseRef<'a> {
    axis: SplitAxis,
    children: &'a [PaneNode],
    weights: &'a [f64],
}

/// The axis is tolerated, a newer build's costing the split its direction;
/// the children are strict, a split with none being no split.
#[derive(Deserialize)]
struct SplitCase {
    #[serde(default)]
    axis: Value,
    children: Vec<PaneNode>,
    #[serde(default)]
    weights: Vec<f64>,
}

#[derive(Deserialize)]
struct Cases {
    terminal: Option<TerminalCase>,
    split: Option<SplitCase>,
}

/// Weights that are missing or do not line up are replaced by equal shares:
/// the pane view lays children out by weight index.
impl<'de> Deserialize<'de> for PaneNode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let cases = Cases::deserialize(deserializer)?;
        if let Some(terminal) = cases.terminal {
            return Ok(PaneNode::Terminal(terminal.id));
        }
        let split = cases
            .split
            .ok_or_else(|| de::Error::custom("a pane is neither a terminal nor a split"))?;
        let axis = SplitAxis::deserialize(split.axis).unwrap_or(SplitAxis::Horizontal);
        if split.weights.len() == split.children.len() && all_weights_usable(&split.weights) {
            Ok(PaneNode::Split {
                axis,
                children: split.children,
                weights: split.weights,
            })
        } else {
            Ok(PaneNode::split(axis, split.children))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(count: usize) -> Vec<SessionId> {
        (0..count).map(|_| SessionId::new()).collect()
    }

    fn read(json: &str) -> serde_json::Result<PaneNode> {
        serde_json::from_str(json)
    }

    #[test]
    fn a_tree_lists_its_terminals_in_display_order() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::split(
            SplitAxis::Horizontal,
            vec![
                PaneNode::Terminal(a),
                PaneNode::split(
                    SplitAxis::Vertical,
                    vec![PaneNode::Terminal(b), PaneNode::Terminal(c)],
                ),
            ],
        );

        assert_eq!(tree.session_ids(), [a, b, c]);
        assert!(tree.contains(c));
        assert!(!tree.contains(SessionId::new()));
        assert!(!tree.is_leaf());
    }

    #[test]
    fn a_tree_is_written_in_the_shape_swift_wrote_and_read_back() {
        let [a, b] = ids(2)[..] else { panic!() };
        let tree = PaneNode::Split {
            axis: SplitAxis::Vertical,
            children: vec![PaneNode::Terminal(a), PaneNode::Terminal(b)],
            weights: vec![2.0, 1.0],
        };

        let written = serde_json::to_value(&tree).unwrap();

        assert_eq!(
            written,
            serde_json::json!({"split": {"axis": "vertical", "weights": [2.0, 1.0], "children": [
                {"terminal": {"_0": a.to_string()}}, {"terminal": {"_0": b.to_string()}}]}})
        );
        assert_eq!(read(&written.to_string()).unwrap(), tree);
    }

    #[test]
    fn missing_or_misaligned_weights_read_as_equal_shares() {
        let [a, b] = ids(2)[..] else { panic!() };
        let children = format!(r#"[{{"terminal":{{"_0":"{a}"}}}},{{"terminal":{{"_0":"{b}"}}}}]"#);
        for weights in [
            "",
            r#","weights":[1]"#,
            r#","weights":[1,0]"#,
            r#","weights":[1e308,1e308]"#,
        ] {
            let tree = read(&format!(
                r#"{{"split":{{"axis":"horizontal","children":{children}{weights}}}}}"#
            ))
            .unwrap();
            let PaneNode::Split { weights, .. } = tree else {
                panic!("not a split")
            };
            assert_eq!(weights, [1.0, 1.0]);
        }
    }

    #[test]
    fn an_axis_a_newer_build_named_reads_as_horizontal() {
        let a = SessionId::new();
        let tree = read(&format!(
            r#"{{"split":{{"axis":"diagonal","children":[{{"terminal":{{"_0":"{a}"}}}}],"weights":[1]}}}}"#
        ))
        .unwrap();
        assert!(matches!(
            tree,
            PaneNode::Split {
                axis: SplitAxis::Horizontal,
                ..
            }
        ));
    }

    #[test]
    fn a_pane_kind_this_build_does_not_know_fails_the_tree() {
        let a = SessionId::new();
        assert!(
            read(&format!(
                r#"{{"stack":{{"pages":[{{"terminal":{{"_0":"{a}"}}}}]}}}}"#
            ))
            .is_err()
        );
        assert!(read(r#"{"split":{"axis":"horizontal"}}"#).is_err());
    }

    fn leaf(id: SessionId) -> PaneNode {
        PaneNode::Terminal(id)
    }

    #[test]
    fn removing_the_only_terminal_empties_the_tree_and_an_absent_one_changes_nothing() {
        let [a, b] = ids(2)[..] else { panic!() };
        assert_eq!(leaf(a).removing(a), None);
        assert_eq!(leaf(a).removing(b), Some(leaf(a)));
    }

    #[test]
    fn nested_splits_collapse_from_the_inside_out() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let inner = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), inner]);

        let without_c = tree.removing(c).unwrap();
        assert_eq!(
            without_c,
            PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)])
        );
        assert_eq!(without_c.removing(b), Some(leaf(a)));
    }

    #[test]
    fn splitting_a_leaf_replaces_it_with_both() {
        let [a, b] = ids(2)[..] else { panic!() };
        assert_eq!(
            leaf(a).splitting(a, b, SplitAxis::Vertical),
            PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)])
        );
    }

    #[test]
    fn splitting_along_the_same_axis_adds_a_sibling_and_halves_its_share() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        assert_eq!(
            tree.splitting(b, c, SplitAxis::Vertical),
            PaneNode::Split {
                axis: SplitAxis::Vertical,
                children: vec![leaf(a), leaf(b), leaf(c)],
                weights: vec![1.0, 0.5, 0.5],
            }
        );
    }

    #[test]
    fn splitting_across_the_axis_nests() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        let nested = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        assert_eq!(
            tree.splitting(b, c, SplitAxis::Horizontal),
            PaneNode::split(SplitAxis::Vertical, vec![leaf(a), nested])
        );
    }

    #[test]
    fn splitting_an_unknown_terminal_changes_nothing() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        assert_eq!(
            tree.splitting(c, SessionId::new(), SplitAxis::Horizontal),
            tree
        );
    }

    #[test]
    fn splitting_a_misaligned_split_realigns_its_weights() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::Split {
            axis: SplitAxis::Vertical,
            children: vec![leaf(a), leaf(b)],
            weights: Vec::new(),
        };
        let PaneNode::Split { weights, .. } = tree.splitting(b, c, SplitAxis::Vertical) else {
            panic!("not a split")
        };
        assert_eq!(weights, [1.0, 0.5, 0.5]);
    }

    #[test]
    fn weights_stay_aligned_through_split_and_remove() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree =
            leaf(a)
                .splitting(a, b, SplitAxis::Horizontal)
                .splitting(b, c, SplitAxis::Horizontal);
        let PaneNode::Split { weights, .. } = &tree else {
            panic!("not a split")
        };
        assert_eq!(weights, &[1.0, 0.5, 0.5]);

        assert_eq!(
            tree.removing(a),
            Some(PaneNode::Split {
                axis: SplitAxis::Horizontal,
                children: vec![leaf(b), leaf(c)],
                weights: vec![0.5, 0.5],
            })
        );
    }

    #[test]
    fn weights_are_set_at_a_path_and_a_bad_path_or_count_changes_nothing() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let nested = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), nested]);

        let updated = tree.setting_weights(&[3.0, 1.0], &[1]);
        let PaneNode::Split { children, .. } = updated else {
            panic!("shape changed")
        };
        let PaneNode::Split { weights, .. } = &children[1] else {
            panic!("shape changed")
        };
        assert_eq!(weights, &[3.0, 1.0]);
        assert_eq!(tree.setting_weights(&[1.0, 2.0, 3.0], &[]), tree);
        assert_eq!(tree.setting_weights(&[2.0, 1.0], &[5]), tree);
        assert_eq!(tree.setting_weights(&[2.0, 1.0], &[0]), tree, "a leaf");
    }

    #[test]
    fn a_split_is_found_by_its_path_and_a_leaf_or_a_bad_path_is_none() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let nested = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), nested]);

        assert_eq!(tree.split_at(&[]).map(|it| it.0), Some(SplitAxis::Vertical));
        let (axis, children) = tree.split_at(&[1]).unwrap();
        assert_eq!((axis, children.len()), (SplitAxis::Horizontal, 2));
        assert!(tree.split_at(&[0]).is_none());
        assert!(tree.split_at(&[2]).is_none());
        assert!(leaf(a).split_at(&[]).is_none());
    }

    #[test]
    fn a_closing_pane_hands_its_room_to_the_one_before_it_else_the_one_after() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let nested = PaneNode::split(SplitAxis::Vertical, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Horizontal, vec![leaf(a), nested]);

        assert_eq!(tree.neighbour(c), Some(b));
        assert_eq!(tree.neighbour(b), Some(c));
        assert_eq!(tree.neighbour(a), Some(b), "the next child's first pane");
        assert_eq!(leaf(a).neighbour(a), None);
    }

    #[test]
    fn reading_order_runs_along_each_row_before_the_next() {
        let [top_left, bottom_left, right] = ids(3)[..] else {
            panic!()
        };
        let column = PaneNode::split(SplitAxis::Vertical, vec![leaf(top_left), leaf(bottom_left)]);
        let tree = PaneNode::split(SplitAxis::Horizontal, vec![column, leaf(right)]);

        assert_eq!(tree.session_ids(), [top_left, bottom_left, right]);
        assert_eq!(
            tree.session_ids_in_reading_order(),
            [top_left, right, bottom_left]
        );
    }

    #[test]
    fn pruning_collapses_a_split_left_with_one_child_and_keeps_the_others_weights() {
        let [a, b, c] = ids(3)[..] else { panic!() };
        let tree = PaneNode::Split {
            axis: SplitAxis::Horizontal,
            children: vec![
                PaneNode::Terminal(a),
                PaneNode::Terminal(b),
                PaneNode::Terminal(c),
            ],
            weights: vec![1.0, 2.0, 3.0],
        };

        let without_b = tree.pruning(&mut |id| id == b).unwrap();
        assert_eq!(
            without_b,
            PaneNode::Split {
                axis: SplitAxis::Horizontal,
                children: vec![PaneNode::Terminal(a), PaneNode::Terminal(c)],
                weights: vec![1.0, 3.0],
            }
        );
        assert_eq!(tree.pruning(&mut |id| id != c), Some(PaneNode::Terminal(c)));
        assert_eq!(tree.pruning(&mut |_| true), None);
    }
}
