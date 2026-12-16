use blitz_dom::{BaseDocument, DocumentMutator, NodeId, local_name, qual_name};

/// What a browser writes over a `<details>` that has no summary.
const UNWRITTEN_SUMMARY: &str = "Details";

/// Puts all that is under a `<details>`' summary in one element: Blitz hides a closed one's
/// elements and not its bare text.
pub(super) fn wrap_bodies(document: &mut BaseDocument) {
    let found = document.query_selector_all("details").unwrap_or_default();
    for details in found {
        let mut mutator = document.mutate();
        let mut body = mutator.child_ids(details).to_vec();
        let written = body.iter().position(|child| {
            mutator
                .element_name(*child)
                .is_some_and(|name| name.local == local_name!("summary"))
        });
        let summary = match written {
            Some(index) => body.remove(index),
            None => unwritten_summary(&mut mutator),
        };
        let wrapper = mutator.create_element(qual_name!("div", html), Vec::new());
        for child in mutator.child_ids(details) {
            mutator.remove_node(child);
        }
        mutator.append_children(wrapper, &body);
        mutator.append_children(details, &[summary, wrapper]);
    }
}

fn unwritten_summary(mutator: &mut DocumentMutator<'_>) -> NodeId {
    let summary = mutator.create_element(qual_name!("summary", html), Vec::new());
    let text = mutator.create_text_node(UNWRITTEN_SUMMARY);
    mutator.append_children(summary, &[text]);
    summary
}
