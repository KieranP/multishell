//! A Markdown file's HTML blocks, read as one HTML document with the Markdown between them
//! blanked, so a later block's `</details>` closes what an earlier one opened.

use tree_sitter::Node;

use super::heading_tag_blocks::heading_tag_blocks;
use super::{Block, clamped, line_marker_ranges};
use crate::Language;
use crate::bytes::is_indent;
use crate::injection::Injection;

/// CommonMark's processing instruction and CDATA blocks, which HTML's grammar misreads.
const FOREIGN_OPENERS: [&[u8]; 2] = [b"<?", b"<![CDATA["];

pub(super) fn injection(html_blocks: &[Node<'_>], root: Node<'_>, text: &str) -> Option<Injection> {
    let mut blocks: Vec<Block> = html_blocks
        .iter()
        .filter_map(|node| block(*node, text))
        .chain(heading_tag_blocks(root, text))
        .collect();
    blocks.sort_by_key(|block| block.range.start);
    let first = blocks.first()?.range.start;
    let last = blocks.last()?.range.end;
    let between = blocks
        .iter()
        .zip(blocks.iter().skip(1))
        .map(|(block, next)| block.range.end..next.range.start)
        .filter(|range| !range.is_empty())
        .collect();
    Some(Injection {
        line_markers: blocks
            .into_iter()
            .flat_map(|block| block.line_markers)
            .collect(),
        host_ranges: between,
        ..Injection::new(first..last, Language::Html)
    })
}

fn block(node: Node<'_>, text: &str) -> Option<Block> {
    let range = clamped(node.byte_range(), text.len());
    if range.is_empty() {
        return None;
    }
    let written = text.as_bytes().get(range.clone())?;
    let indent = written.iter().take_while(|&&byte| is_indent(byte)).count();
    let (_, opening) = written.split_at(indent);
    if FOREIGN_OPENERS
        .iter()
        .any(|opener| opening.starts_with(opener))
    {
        return None;
    }
    Some(Block {
        range,
        line_markers: line_marker_ranges(node),
    })
}

#[cfg(test)]
mod tests;
