use std::ops::Range;

use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor, QueryMatch, Tree};

use crate::ranges::meets_any;

pub(crate) struct Capture<'tree> {
    pub(crate) pattern: usize,
    pub(crate) index: u32,
    pub(crate) node: Node<'tree>,
}

/// Each capture meeting one of `kept`, or every one where `None`, of the matches `allows` lets
/// through, in match order. One cursor walks every kept range, as one each walks the tree again.
pub(crate) fn captures<'tree>(
    query: &Query,
    tree: &'tree Tree,
    text: &str,
    kept: Option<&[Range<usize>]>,
    allows: impl Fn(&QueryMatch<'_, 'tree>) -> bool,
) -> Vec<Capture<'tree>> {
    let mut cursor = QueryCursor::new();
    if let Some((first, last)) = kept.and_then(|kept| Some((kept.first()?, kept.last()?))) {
        cursor.set_byte_range(first.start..last.end);
    }
    let bytes = text.as_bytes();
    // Markdown's tree runs one newline past the text it was given, the text being read here.
    let node_text = |node: Node<'_>| {
        let end = node.end_byte().min(bytes.len());
        std::iter::once(bytes.get(node.start_byte()..end).unwrap_or_default())
    };
    let mut matches = cursor.matches(query, tree.root_node(), node_text);
    let mut found = Vec::new();
    while let Some(matched) = matches.next() {
        if !allows(matched) {
            continue;
        }
        found.extend(
            matched
                .captures()
                .iter()
                .filter(|capture| {
                    kept.is_none_or(|kept| meets_any(kept, &capture.node.byte_range()))
                })
                .map(|capture| Capture {
                    pattern: matched.pattern_index,
                    index: capture.index,
                    node: capture.node,
                }),
        );
    }
    found
}
