mod fenced_code_block;
mod heading_tag_blocks;
mod html_blocks;

use std::ops::Range;

use tree_sitter::{Node, Tree};

pub(crate) use fenced_code_block::{fence_name, fence_prefix};

use super::Injections;
use crate::ranges::meets_any;

pub(super) const QUERY: &str = "(fenced_code_block) @code_block (html_block) @html_block";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkdownCapture {
    CodeBlock,
    HtmlBlock,
}

impl MarkdownCapture {
    pub(super) fn named(capture: &str) -> Option<Self> {
        match capture {
            "code_block" => Some(Self::CodeBlock),
            "html_block" => Some(Self::HtmlBlock),
            _ => None,
        }
    }
}

/// A block's range and its later lines' quote markers or list indents.
struct Block {
    range: Range<usize>,
    line_markers: Vec<Range<usize>>,
}

/// A code block reaching a kept range, and the HTML blocks as one where it reaches one; the
/// HTML blocks are found from the whole file, as a later one closes what an earlier opened.
pub(super) fn injections<'tree>(
    found: impl Iterator<Item = (MarkdownCapture, Node<'tree>)>,
    tree: &'tree Tree,
    text: &str,
    kept: Option<&[Range<usize>]>,
) -> Injections {
    let mut injections = Injections::default();
    let mut html_blocks = Vec::new();
    for (found, node) in found {
        match found {
            MarkdownCapture::CodeBlock => {
                if kept.is_none_or(|kept| meets_any(kept, &node.byte_range())) {
                    injections.push(fenced_code_block::injection(node, text));
                }
            }
            MarkdownCapture::HtmlBlock => html_blocks.push(node),
        }
    }
    let html = html_blocks::injection(&html_blocks, tree.root_node(), text)
        .filter(|html| kept.is_none_or(|kept| html.reaches(kept)));
    injections.push(html);
    injections
}

/// A Markdown quote's `>` marker or list item's indent, which the grammar repeats on each line.
fn is_line_marker(node: Node<'_>) -> bool {
    node.kind() == "block_continuation"
}

/// The non-empty line markers among its children: every line's but its first, and in an
/// `html_block` the next line's too, the grammar closing the block after it.
fn line_marker_ranges(node: Node<'_>) -> Vec<Range<usize>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| is_line_marker(*child))
        .map(|child| child.byte_range())
        .filter(|range| !range.is_empty())
        .collect()
}

/// Clamped to the text, as a block may run into the newline the grammar was given past it.
fn clamped(range: Range<usize>, len: usize) -> Range<usize> {
    range.start.min(len)..range.end.min(len)
}
