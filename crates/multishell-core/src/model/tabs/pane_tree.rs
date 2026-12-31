//! The arrangement of terminals inside one tab: a leaf per terminal, a split
//! per divider, with the weights a divider drag writes back.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::shared::decoding::present_or_default;
use crate::shared::id::PaneId;
use crate::shared::layout::{SplitAxis, all_weights_usable, equal_weights, split_sizes};

/// Where a pane is in its tab, as shares of the tab's width and height.
#[derive(Clone, Copy, Debug)]
pub(super) struct PaneFrame {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

/// One column's thirds and another's halves sum differently in the last bits.
pub(super) const ROUNDING: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub enum PaneNode {
    Terminal(PaneId),
    Split {
        axis: SplitAxis,
        sides: Vec<PaneSide>,
    },
}

/// One side of a split and its share of the room, relative to the others'.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneSide {
    pub pane: PaneNode,
    weight: f64,
}

pub fn weights_of(sides: &[PaneSide]) -> Vec<f64> {
    sides.iter().map(|side| side.weight).collect()
}

impl PaneNode {
    /// A split sharing its room equally.
    pub fn split(axis: SplitAxis, panes: Vec<PaneNode>) -> PaneNode {
        let weights = equal_weights(panes.len());
        PaneNode::weighted_split(axis, panes.into_iter().zip(weights))
    }

    pub(crate) fn weighted_split(
        axis: SplitAxis,
        weighted_panes: impl IntoIterator<Item = (PaneNode, f64)>,
    ) -> PaneNode {
        let sides = weighted_panes
            .into_iter()
            .map(|(pane, weight)| PaneSide { pane, weight })
            .collect();
        PaneNode::Split { axis, sides }
    }

    /// Every terminal in display order.
    pub fn session_ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        self.collect_session_ids(&mut ids);
        ids
    }

    fn collect_session_ids(&self, into: &mut Vec<PaneId>) {
        match self {
            PaneNode::Terminal(id) => into.push(*id),
            PaneNode::Split { sides, .. } => {
                for side in sides {
                    side.pane.collect_session_ids(into);
                }
            }
        }
    }

    pub(crate) fn first_session(&self) -> Option<PaneId> {
        self.session_ids().first().copied()
    }

    pub fn contains(&self, session: PaneId) -> bool {
        match self {
            PaneNode::Terminal(id) => *id == session,
            PaneNode::Split { sides, .. } => sides.iter().any(|it| it.pane.contains(session)),
        }
    }

    pub fn is_leaf(&self) -> bool {
        matches!(self, PaneNode::Terminal(_))
    }

    /// Drops one terminal, collapsing a split left with a single child.
    /// `None` when nothing is left.
    pub fn removing(&self, session: PaneId) -> Option<PaneNode> {
        self.pruning(&mut |id| id == session)
    }

    /// Splits the terminal `target` in half for `added`. The enclosing split's
    /// own axis adds a sibling, as tmux does; another axis nests.
    pub(crate) fn splitting(&self, target: PaneId, added: PaneId, axis: SplitAxis) -> PaneNode {
        match self {
            PaneNode::Terminal(id) if *id == target => PaneNode::split(
                axis,
                vec![PaneNode::Terminal(target), PaneNode::Terminal(added)],
            ),
            PaneNode::Terminal(_) => self.clone(),
            PaneNode::Split {
                axis: own_axis,
                sides,
            } => {
                let is_target = |side: &PaneSide| side.pane == PaneNode::Terminal(target);
                if *own_axis == axis && sides.iter().any(is_target) {
                    let halved = |side: &PaneSide| PaneSide {
                        pane: side.pane.clone(),
                        weight: side.weight / 2.0,
                    };
                    let mut sides_after = Vec::with_capacity(sides.len() + 1);
                    for side in sides {
                        if !is_target(side) {
                            sides_after.push(side.clone());
                            continue;
                        }
                        let kept = halved(side);
                        let added = PaneSide {
                            pane: PaneNode::Terminal(added),
                            weight: kept.weight,
                        };
                        sides_after.extend([kept, added]);
                    }
                    return PaneNode::Split {
                        axis: *own_axis,
                        sides: sides_after,
                    };
                }
                PaneNode::Split {
                    axis: *own_axis,
                    sides: with_each_pane(sides, |pane| pane.splitting(target, added, axis)),
                }
            }
        }
    }

    /// The same tree with `replacement` in `target`'s place.
    pub(crate) fn replacing(&self, target: PaneId, replacement: PaneId) -> PaneNode {
        match self {
            PaneNode::Terminal(id) if *id == target => PaneNode::Terminal(replacement),
            PaneNode::Terminal(_) => self.clone(),
            PaneNode::Split { axis, sides } => PaneNode::Split {
                axis: *axis,
                sides: with_each_pane(sides, |pane| pane.replacing(target, replacement)),
            },
        }
    }

    /// The split at `path`, each step a side's index from this node down;
    /// `None` where a pane or nothing is.
    pub fn split_at(&self, path: &[usize]) -> Option<(SplitAxis, &[PaneSide])> {
        let PaneNode::Split { axis, sides } = self else {
            return None;
        };
        match path.split_first() {
            None => Some((*axis, sides)),
            Some((head, rest)) => sides.get(*head)?.pane.split_at(rest),
        }
    }

    /// The shares of the split at `path`, one a side.
    pub fn weights_at(&self, path: &[usize]) -> Option<Vec<f64>> {
        self.split_at(path).map(|(_, sides)| weights_of(sides))
    }

    /// Every split's way down the tree, with how many sides it has.
    pub fn splits(&self) -> Vec<(Vec<usize>, usize)> {
        let PaneNode::Split { sides, .. } = self else {
            return Vec::new();
        };
        let mut splits = vec![(Vec::new(), sides.len())];
        for (index, side) in sides.iter().enumerate() {
            splits.extend(side.pane.splits().into_iter().map(|(mut path, count)| {
                path.insert(0, index);
                (path, count)
            }));
        }
        splits
    }

    /// The same tree with the weights of the split at `path` replaced; a
    /// count other than its sides' changes nothing.
    pub(crate) fn setting_weights(&self, new_weights: &[f64], path: &[usize]) -> PaneNode {
        let mut tree = self.clone();
        if let Some(sides) = tree.sides_at_mut(path)
            && sides.len() == new_weights.len()
        {
            for (side, weight) in sides.iter_mut().zip(new_weights) {
                side.weight = *weight;
            }
        }
        tree
    }

    fn sides_at_mut(&mut self, path: &[usize]) -> Option<&mut [PaneSide]> {
        let PaneNode::Split { sides, .. } = self else {
            return None;
        };
        match path.split_first() {
            None => Some(sides),
            Some((head, rest)) => sides.get_mut(*head)?.pane.sides_at_mut(rest),
        }
    }

    /// The pane beside `session` in its own split, which grows into its room
    /// when it closes: the one before it, else the one after.
    pub(crate) fn neighbour(&self, session: PaneId) -> Option<PaneId> {
        let PaneNode::Split { sides, .. } = self else {
            return None;
        };
        let index = sides.iter().position(|side| side.pane.contains(session))?;
        let own = &sides.get(index)?.pane;
        if *own != PaneNode::Terminal(session) {
            return own.neighbour(session);
        }
        if let Some(before) = index.checked_sub(1) {
            return sides.get(before)?.pane.session_ids().last().copied();
        }
        sides.get(1)?.pane.first_session()
    }

    /// Top to bottom, then left to right, by each pane's top-left corner: the
    /// tree's own order puts a column's lower pane before the next column's top.
    pub fn session_ids_in_reading_order(&self) -> Vec<PaneId> {
        let mut frames = self.frames();
        let rounded = |value: f64| (value / ROUNDING).round();
        frames.sort_by(|a, b| {
            (rounded(a.1.y), rounded(a.1.x))
                .partial_cmp(&(rounded(b.1.y), rounded(b.1.x)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        frames.into_iter().map(|(id, _)| id).collect()
    }

    pub(super) fn frames(&self) -> Vec<(PaneId, PaneFrame)> {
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

    fn collect_frames(&self, frame: PaneFrame, into: &mut Vec<(PaneId, PaneFrame)>) {
        match self {
            PaneNode::Terminal(id) => into.push((*id, frame)),
            PaneNode::Split { axis, sides } => {
                let weights = weights_of(sides);
                let mut offset = 0.0;
                for (side, share) in sides.iter().zip(split_sizes(&weights, 1.0)) {
                    let side_frame = match axis {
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
                    side.pane.collect_frames(side_frame, into);
                    offset += share;
                }
            }
        }
    }

    /// Drops every terminal `should_drop` names, in display order, collapsing
    /// the splits that leaves. `None` when nothing is left.
    pub(crate) fn pruning(&self, should_drop: &mut impl FnMut(PaneId) -> bool) -> Option<PaneNode> {
        match self {
            PaneNode::Terminal(id) => (!should_drop(*id)).then_some(self.clone()),
            PaneNode::Split { axis, sides } => {
                let mut kept: Vec<PaneSide> = Vec::new();
                for side in sides {
                    if let Some(pane) = side.pane.pruning(should_drop) {
                        let weight = side.weight;
                        kept.push(PaneSide { pane, weight });
                    }
                }
                match kept.len() {
                    0 | 1 => kept.pop().map(|side| side.pane),
                    _ => Some(PaneNode::Split {
                        axis: *axis,
                        sides: kept,
                    }),
                }
            }
        }
    }
}

/// The sides with their weights, each pane as `change` makes it.
fn with_each_pane(sides: &[PaneSide], change: impl Fn(&PaneNode) -> PaneNode) -> Vec<PaneSide> {
    let changed = |side: &PaneSide| PaneSide {
        pane: change(&side.pane),
        weight: side.weight,
    };
    sides.iter().map(changed).collect()
}

/// Written as state files hold it:
/// `{"terminal":{"_0":id}}` and `{"split":{"axis","children","weights"}}`.
impl Serialize for PaneNode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            PaneNode::Terminal(id) => {
                map.serialize_entry("terminal", &TerminalCase { id: *id })?;
            }
            PaneNode::Split { axis, sides } => {
                let case = SplitCaseRef {
                    axis: *axis,
                    children: sides.iter().map(|side| &side.pane).collect(),
                    weights: weights_of(sides),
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
    id: PaneId,
}

#[derive(Serialize)]
struct SplitCaseRef<'a> {
    axis: SplitAxis,
    children: Vec<&'a PaneNode>,
    weights: Vec<f64>,
}

/// The axis is tolerated, a newer build's costing the split its direction;
/// the children are strict, a split with none being no split.
#[derive(Deserialize)]
struct SplitCase {
    #[serde(default)]
    axis: Value,
    children: Vec<PaneNode>,
    #[serde(default, deserialize_with = "present_or_default")]
    weights: Vec<f64>,
}

#[derive(Deserialize)]
struct Cases {
    terminal: Option<TerminalCase>,
    split: Option<SplitCase>,
}

/// Weights that are missing, unusable or do not line up are replaced by
/// equal shares, so every side has one.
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
            let weighted_panes = split.children.into_iter().zip(split.weights);
            Ok(PaneNode::weighted_split(axis, weighted_panes))
        } else {
            Ok(PaneNode::split(axis, split.children))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::pane_ids;
    use super::*;

    fn weights_at_top(tree: &PaneNode) -> Vec<f64> {
        tree.weights_at(&[]).unwrap()
    }

    fn read(json: &str) -> serde_json::Result<PaneNode> {
        serde_json::from_str(json)
    }

    #[test]
    fn a_tree_lists_its_terminals_in_display_order() {
        let [a, b, c] = pane_ids();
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
        assert!(!tree.contains(PaneId::new()));
        assert!(!tree.is_leaf());
    }

    #[test]
    fn a_tree_is_written_in_the_shape_state_files_hold_and_read_back() {
        let [a, b] = pane_ids();
        let tree = PaneNode::weighted_split(SplitAxis::Vertical, [(leaf(a), 2.0), (leaf(b), 1.0)]);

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
        let [a, b] = pane_ids();
        let children = format!(r#"[{{"terminal":{{"_0":"{a}"}}}},{{"terminal":{{"_0":"{b}"}}}}]"#);
        for weights in [
            "",
            r#","weights":null"#,
            r#","weights":[1]"#,
            r#","weights":[1,0]"#,
            r#","weights":[1e308,1e308]"#,
        ] {
            let tree = read(&format!(
                r#"{{"split":{{"axis":"horizontal","children":{children}{weights}}}}}"#
            ))
            .unwrap();
            assert_eq!(weights_at_top(&tree), [1.0, 1.0]);
        }
    }

    #[test]
    fn a_split_is_written_back_with_the_weights_it_was_read_with_or_equal_ones() {
        let [a, b] = pane_ids();
        let split = |weights: &str| {
            format!(
                r#"{{"split":{{"axis":"vertical","children":[{{"terminal":{{"_0":"{a}"}}}},{{"terminal":{{"_0":"{b}"}}}}],"weights":{weights}}}}}"#
            )
        };
        for (saved, rewritten) in [
            ("[2.5,0.5]", "[2.5,0.5]"),
            ("[]", "[1.0,1.0]"),
            ("[1,2,3]", "[1.0,1.0]"),
            ("[-1,2]", "[1.0,1.0]"),
        ] {
            let tree = read(&split(saved)).unwrap();
            let rewritten: Value = serde_json::from_str(&split(rewritten)).unwrap();
            assert_eq!(serde_json::to_value(&tree).unwrap(), rewritten, "{saved}");
        }
        let empty = r#"{"split":{"axis":"vertical","children":[],"weights":[]}}"#;
        let empty: Value = serde_json::from_str(empty).unwrap();
        let tree = read(&empty.to_string()).unwrap();
        assert_eq!(serde_json::to_value(&tree).unwrap(), empty);
        assert!(read(&split("[\"wide\",1]")).is_err());
    }

    #[test]
    fn an_axis_a_newer_build_named_reads_as_horizontal() {
        let a = PaneId::new();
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
        let a = PaneId::new();
        assert!(
            read(&format!(
                r#"{{"stack":{{"pages":[{{"terminal":{{"_0":"{a}"}}}}]}}}}"#
            ))
            .is_err()
        );
        assert!(read(r#"{"split":{"axis":"horizontal"}}"#).is_err());
    }

    fn leaf(id: PaneId) -> PaneNode {
        PaneNode::Terminal(id)
    }

    #[test]
    fn removing_the_only_terminal_empties_the_tree_and_an_absent_one_changes_nothing() {
        let [a, b] = pane_ids();
        assert_eq!(leaf(a).removing(a), None);
        assert_eq!(leaf(a).removing(b), Some(leaf(a)));
    }

    #[test]
    fn nested_splits_collapse_from_the_inside_out() {
        let [a, b, c] = pane_ids();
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
        let [a, b] = pane_ids();
        assert_eq!(
            leaf(a).splitting(a, b, SplitAxis::Vertical),
            PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)])
        );
    }

    #[test]
    fn splitting_along_the_same_axis_adds_a_sibling_and_halves_its_share() {
        let [a, b, c] = pane_ids();
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        assert_eq!(
            tree.splitting(b, c, SplitAxis::Vertical),
            PaneNode::weighted_split(
                SplitAxis::Vertical,
                [(leaf(a), 1.0), (leaf(b), 0.5), (leaf(c), 0.5)]
            )
        );
    }

    #[test]
    fn splitting_across_the_axis_nests() {
        let [a, b, c] = pane_ids();
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        let nested = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        assert_eq!(
            tree.splitting(b, c, SplitAxis::Horizontal),
            PaneNode::split(SplitAxis::Vertical, vec![leaf(a), nested])
        );
    }

    #[test]
    fn splitting_an_unknown_terminal_changes_nothing() {
        let [a, b, c] = pane_ids();
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        assert_eq!(
            tree.splitting(c, PaneId::new(), SplitAxis::Horizontal),
            tree
        );
    }

    #[test]
    fn weights_stay_aligned_through_split_and_remove() {
        let [a, b, c] = pane_ids();
        let tree =
            leaf(a)
                .splitting(a, b, SplitAxis::Horizontal)
                .splitting(b, c, SplitAxis::Horizontal);
        assert_eq!(weights_at_top(&tree), [1.0, 0.5, 0.5]);

        assert_eq!(
            tree.removing(a),
            Some(PaneNode::weighted_split(
                SplitAxis::Horizontal,
                [(leaf(b), 0.5), (leaf(c), 0.5)]
            ))
        );
    }

    #[test]
    fn weights_are_set_at_a_path_and_a_bad_path_or_count_changes_nothing() {
        let [a, b, c] = pane_ids();
        let nested = PaneNode::split(SplitAxis::Horizontal, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), nested]);

        let updated = tree.setting_weights(&[3.0, 1.0], &[1]);
        assert_eq!(updated.weights_at(&[1]), Some(vec![3.0, 1.0]));
        assert_eq!(updated.weights_at(&[]), tree.weights_at(&[]));
        assert_eq!(tree.setting_weights(&[1.0, 2.0, 3.0], &[]), tree);
        assert_eq!(tree.setting_weights(&[2.0, 1.0], &[5]), tree);
        assert_eq!(tree.setting_weights(&[2.0, 1.0], &[0]), tree, "a leaf");
    }

    #[test]
    fn a_split_is_found_by_its_path_and_a_leaf_or_a_bad_path_is_none() {
        let [a, b, c] = pane_ids();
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
        let [a, b, c] = pane_ids();
        let nested = PaneNode::split(SplitAxis::Vertical, vec![leaf(b), leaf(c)]);
        let tree = PaneNode::split(SplitAxis::Horizontal, vec![leaf(a), nested]);

        assert_eq!(tree.neighbour(c), Some(b));
        assert_eq!(tree.neighbour(b), Some(c));
        assert_eq!(tree.neighbour(a), Some(b), "the next child's first pane");
        assert_eq!(leaf(a).neighbour(a), None);

        let row = PaneNode::split(SplitAxis::Horizontal, vec![leaf(a), leaf(b), leaf(c)]);
        assert_eq!(row.neighbour(b), Some(a));

        let column = PaneNode::split(SplitAxis::Vertical, vec![leaf(a), leaf(b)]);
        let tree = PaneNode::split(SplitAxis::Horizontal, vec![column, leaf(c)]);
        assert_eq!(tree.neighbour(c), Some(b), "the child before's last pane");
    }

    #[test]
    fn reading_order_runs_along_each_row_before_the_next() {
        let [top_left, bottom_left, right] = pane_ids();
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
        let [a, b, c] = pane_ids();
        let tree = PaneNode::weighted_split(
            SplitAxis::Horizontal,
            [(leaf(a), 1.0), (leaf(b), 2.0), (leaf(c), 3.0)],
        );

        let without_b = tree.pruning(&mut |id| id == b).unwrap();
        assert_eq!(
            without_b,
            PaneNode::weighted_split(SplitAxis::Horizontal, [(leaf(a), 1.0), (leaf(c), 3.0)])
        );
        assert_eq!(tree.pruning(&mut |id| id != c), Some(PaneNode::Terminal(c)));
        assert_eq!(tree.pruning(&mut |_| true), None);
    }
}
