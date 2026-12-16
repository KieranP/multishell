use std::collections::HashSet;

use blitz_dom::{BaseDocument, NodeId, local_name, qual_name};

/// Writes each image's alt text where it would be, once it is known not to come. `awaited` holds
/// the addresses still being read.
pub(super) fn write_for_missing_images(document: &mut BaseDocument, awaited: &HashSet<String>) {
    for (image, text) in missing(document, awaited) {
        let mut mutator = document.mutate();
        let written = mutator.create_element(qual_name!("span", html), Vec::new());
        let text = mutator.create_text_node(&text);
        mutator.append_children(written, &[text]);
        mutator.replace_node_with(image, &[written]);
    }
}

fn missing(document: &BaseDocument, awaited: &HashSet<String>) -> Vec<(NodeId, String)> {
    let images = document.query_selector_all("img[alt]").unwrap_or_default();
    images
        .into_iter()
        .filter_map(|image| {
            let element = document.get_node(image)?.element_data()?;
            let alt = element
                .attr(local_name!("alt"))
                .filter(|alt| !alt.trim().is_empty())?;
            let address = element
                .attr(local_name!("src"))
                .and_then(|source| document.base_url().join(source).ok());
            let is_awaited = address.is_some_and(|address| awaited.contains(address.as_str()));
            (element.image_data().is_none() && !is_awaited).then(|| (image, alt.to_owned()))
        })
        .collect()
}
