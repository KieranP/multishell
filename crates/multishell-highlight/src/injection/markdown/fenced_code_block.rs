//! A Markdown fenced code block's body, read in the language its info string names.

use std::ops::Range;

use tree_sitter::Node;

use super::{clamped, is_line_marker, line_marker_ranges};
use crate::Language;
use crate::injection::Injection;

/// The language in a whole info string, cut where the Markdown grammar ends its `language` node,
/// so that a rendered page and its source agree.
pub(crate) fn fence_name(info: &str) -> &str {
    info.trim_start()
        .trim_start_matches(['{', '}'])
        .split(|character: char| character.is_whitespace() || "{},".contains(character))
        .next()
        .unwrap_or_default()
}

/// What to read before a fenced body: PHP's grammar reads all before `<?php` as HTML, and a
/// fence usually leaves the tag out.
pub(crate) fn fence_prefix(language: Language, body: &str) -> &'static str {
    if language == Language::Php && !body.starts_with("<?") {
        "<?php "
    } else {
        ""
    }
}

/// None where the info string names no grammar here, the body keeping Markdown's colour.
pub(super) fn injection(block: Node<'_>, text: &str) -> Option<Injection> {
    let mut cursor = block.walk();
    let children: Vec<Node<'_>> = block.children(&mut cursor).collect();
    let info = children
        .iter()
        .find(|child| child.kind() == "info_string")?;
    let mut info_cursor = info.walk();
    let name = info
        .children(&mut info_cursor)
        .find(|child| child.kind() == "language")?;
    let language = Language::for_code_fence(&text[clamped(name.byte_range(), text.len())])?;
    // Its own fences would recurse a level each; 200 nested overflowed a stack.
    if language == Language::Markdown {
        return None;
    }
    let body_index = children
        .iter()
        .position(|child| child.kind() == "code_fence_content")?;
    let body_node = children[body_index];
    let body = clamped(body_node.byte_range(), text.len());
    if body.is_empty() {
        return None;
    }
    let first_line_marker = body_index
        .checked_sub(1)
        .and_then(|before| first_line_marker(&body, children[before]));
    Some(Injection {
        range: first_line_marker
            .as_ref()
            .map_or(body.start, |marker| marker.start)..body.end,
        prefix: fence_prefix(language, &text[body.clone()]),
        line_markers: first_line_marker
            .into_iter()
            .chain(line_marker_ranges(body_node))
            .collect(),
        ..Injection::new(body, language)
    })
}

/// The body's first line's quote marker or list indent, taken in so that every line is
/// blanked alike and none reads as nested under the first.
fn first_line_marker(body: &Range<usize>, before: Node<'_>) -> Option<Range<usize>> {
    let range = before.byte_range();
    (is_line_marker(before) && range.end == body.start && !range.is_empty()).then_some(range)
}

#[cfg(test)]
mod tests;
