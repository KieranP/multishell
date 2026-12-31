//! What a screen reader is given of a test's window, read back from GPUI's tree.
// Test code alone turns this module on, so a tree it cannot read fails the test.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use gpui::VisualTestContext;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpokenNode {
    pub role: String,
    pub label: String,
    pub description: String,
    pub value: String,
    /// `True` or `False`, empty for what is neither on nor off.
    pub toggled: String,
    pub actions: Vec<String>,
}

pub struct SpokenNodes(Vec<SpokenNode>);

/// The label of what has the keyboard, where a screen reader is told of it.
pub fn focused_label(cx: &mut VisualTestContext) -> Option<String> {
    let tree = spoken_tree(cx);
    let focused = tree["gpui_focus"].as_str()?;
    let label = tree["nodes"][focused]["aria"]["label"].as_str()?;
    Some(label.to_owned())
}

fn spoken_tree(cx: &mut VisualTestContext) -> Value {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&tree.unwrap()).unwrap()
}

impl SpokenNodes {
    pub fn of(cx: &mut VisualTestContext) -> SpokenNodes {
        let tree = spoken_tree(cx);
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| {
            let aria = &node["aria"];
            let text = |key: &str| aria[key].as_str().unwrap_or_default().to_owned();
            SpokenNode {
                role: text("role"),
                label: text("label"),
                description: text("description"),
                value: text("value"),
                toggled: text("toggled"),
                actions: aria["on_action"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|action| Some(action.as_str()?.to_owned()))
                    .collect(),
            }
        });
        SpokenNodes(nodes.collect())
    }

    /// Sorted, as the tree keeps no order a reader could rely on.
    pub fn labels(&self, role: &str) -> Vec<&str> {
        let mut labels: Vec<_> = self.with_role(role).map(|node| &*node.label).collect();
        labels.sort_unstable();
        labels
    }

    pub fn values(&self, role: &str) -> Vec<&str> {
        self.with_role(role).map(|node| &*node.value).collect()
    }

    pub fn labelled(&self, label: &str) -> Vec<&SpokenNode> {
        self.0.iter().filter(|node| node.label == label).collect()
    }

    fn with_role(&self, role: &str) -> impl Iterator<Item = &SpokenNode> {
        self.0.iter().filter(move |node| node.role == role)
    }
}
