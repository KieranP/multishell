//! The arrangement of terminals inside one tab: a leaf per terminal, a split
//! per divider, with the weights a divider drag writes back.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::shared::id::SessionId;
use crate::shared::layout::{SplitAxis, aligned_weights, all_weights_usable, equal_weights};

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
        let [a, b, c] = ids(3)[..] else {
            unreachable!()
        };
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
        let [a, b] = ids(2)[..] else { unreachable!() };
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
        let [a, b] = ids(2)[..] else { unreachable!() };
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

    #[test]
    fn pruning_collapses_a_split_left_with_one_child_and_keeps_the_others_weights() {
        let [a, b, c] = ids(3)[..] else {
            unreachable!()
        };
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
