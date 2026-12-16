//! What a screen reader is given of a test's window, read back from the tree
//! GPUI builds for one.

use gpui::VisualTestContext;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SpokenNode {
    pub(crate) role: String,
    pub(crate) label: String,
    pub(crate) description: String,
    pub(crate) value: String,
    /// `True` or `False`, empty for what is neither on nor off.
    pub(crate) toggled: String,
    pub(crate) actions: Vec<String>,
}

pub(crate) struct SpokenNodes(Vec<SpokenNode>);

impl SpokenNodes {
    pub(crate) fn of(cx: &mut VisualTestContext) -> SpokenNodes {
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        let tree: Value = serde_json::from_str(&tree.unwrap()).unwrap();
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
    pub(crate) fn labels(&self, role: &str) -> Vec<&str> {
        let mut labels: Vec<_> = self.with_role(role).map(|node| &*node.label).collect();
        labels.sort_unstable();
        labels
    }

    pub(crate) fn values(&self, role: &str) -> Vec<&str> {
        self.with_role(role).map(|node| &*node.value).collect()
    }

    pub(crate) fn labelled(&self, label: &str) -> Vec<&SpokenNode> {
        self.0.iter().filter(|node| node.label == label).collect()
    }

    fn with_role(&self, role: &str) -> impl Iterator<Item = &SpokenNode> {
        self.0.iter().filter(move |node| node.role == role)
    }
}
