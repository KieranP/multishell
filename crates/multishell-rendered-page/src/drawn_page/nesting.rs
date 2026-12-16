use blitz_dom::{BaseDocument, NodeId};

/// As deep as Chrome nests a page. Styling, laying out and painting each recurse once a level,
/// so a page nested without end would overflow the stack and end the app.
const DEEPEST_LEVEL: usize = 512;

/// Moves what is nested past the deepest level up to it, in the order it was written.
pub(super) fn flatten_past_deepest_level(document: &mut BaseDocument) {
    for (node, descendants) in too_deep(document) {
        let mut mutator = document.mutate();
        // From the last, so each is moved alone: its own descendants have left it by then.
        for descendant in descendants.iter().rev() {
            mutator.remove_node(*descendant);
        }
        mutator.append_children(node, &descendants);
    }
}

/// Each node at the deepest level whose children have children, with all its descendants.
fn too_deep(document: &BaseDocument) -> Vec<(NodeId, Vec<NodeId>)> {
    let mut found = Vec::new();
    let mut pending = vec![(document.root_node().id, 0)];
    while let Some((node, level)) = pending.pop() {
        let children = children(document, node);
        if level < DEEPEST_LEVEL {
            pending.extend(children.into_iter().map(|child| (child, level + 1)));
        } else {
            let descendants = descendants(document, node);
            if descendants.len() > children.len() {
                found.push((node, descendants));
            }
        }
    }
    found
}

fn descendants(document: &BaseDocument, node: NodeId) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut pending: Vec<NodeId> = children(document, node).into_iter().rev().collect();
    while let Some(node) = pending.pop() {
        found.push(node);
        pending.extend(children(document, node).into_iter().rev());
    }
    found
}

fn children(document: &BaseDocument, node: NodeId) -> Vec<NodeId> {
    document
        .get_node(node)
        .map_or_else(Vec::new, |node| node.children.iter().copied().collect())
}
