//! The HTML blocks Markdown's grammar misreads: it reads a block tag's name as letters alone, so
//! a line opening with `<h1>` to `<h6>` stays in a paragraph.

use tree_sitter::Node;

use super::{Block, clamped, line_marker_ranges};
use crate::bytes::{index_where, is_indent, is_line_break};
use crate::injection::first_child_of_kind;
use crate::ranges::first_ending_after;

const TAB_STOP: usize = 4;

const CONTAINER_KINDS: [&str; 5] = ["document", "section", "block_quote", "list", "list_item"];

/// The indent CommonMark allows before a block's tag, in columns.
const MAXIMUM_INDENT: usize = 3;

/// Each from its tag to its paragraph's end. Searched for in the text, as capturing every
/// paragraph cost 7% of finding a 1 MiB file's injections.
pub(super) fn heading_tag_blocks(root: Node<'_>, text: &str) -> Vec<Block> {
    let bytes = text.as_bytes();
    let mut blocks = Vec::new();
    // Read once a paragraph: a quoted one mentioning `<h1>` on each of 10,000 lines read its
    // markers again for every mention and ran for minutes.
    let mut paragraph: Option<Block> = None;
    let mut searched = 0;
    loop {
        let tag = index_where(bytes, searched, |byte| byte == b'<');
        if tag >= bytes.len() {
            break;
        }
        searched = tag + 1;
        if !opens_heading_tag(bytes, tag) {
            continue;
        }
        if !paragraph
            .as_ref()
            .is_some_and(|paragraph| paragraph.range.contains(&tag))
        {
            let Some(block) = block_holding(tag, root) else {
                continue;
            };
            // Skipped whole, as a fence of 30,000 `<h1>` lines took 0.43 s looked up line by line.
            if block.kind() != "paragraph" {
                searched = block.end_byte().clamp(searched, bytes.len());
                continue;
            }
            paragraph = Some(range_and_markers(block, text.len()));
        }
        let Some(paragraph) = paragraph.as_ref() else {
            continue;
        };
        if !opens_its_line(tag, paragraph, bytes) {
            continue;
        }
        blocks.push(Block {
            range: tag..paragraph.range.end,
            line_markers: paragraph
                .line_markers
                .iter()
                .filter(|marker| marker.start > tag)
                .cloned()
                .collect(),
        });
        searched = paragraph.range.end.max(searched);
    }
    blocks
}

/// `h1` to `h6` are CommonMark's only block tags with a digit.
fn opens_heading_tag(bytes: &[u8], index: usize) -> bool {
    let at = |offset: usize| bytes.get(index + offset).copied();
    let name = if at(1) == Some(b'/') { 2 } else { 1 };
    let is_heading = at(name).is_some_and(|letter| letter.eq_ignore_ascii_case(&b'h'))
        && at(name + 1).is_some_and(|level| (b'1'..=b'6').contains(&level));
    if !is_heading {
        return false;
    }
    match at(name + 2) {
        None => true,
        Some(b' ' | b'\t' | b'>' | b'\n' | b'\r') => true,
        Some(b'/') => at(name + 3) == Some(b'>'),
        Some(_) => false,
    }
}

/// The paragraph holding `offset`, or else the block holding it that no container is; none
/// where `offset` falls in a container itself.
fn block_holding(offset: usize, root: Node<'_>) -> Option<Node<'_>> {
    let mut node = root.descendant_for_byte_range(offset, offset + 1)?;
    while node.kind() != "paragraph"
        && let Some(parent) = node.parent()
        && !is_container(parent)
    {
        node = parent;
    }
    (!is_container(node)).then_some(node)
}

fn is_container(node: Node<'_>) -> bool {
    CONTAINER_KINDS.contains(&node.kind())
}

/// Its later lines' markers sit in its inline content, and the next line's after it.
fn range_and_markers(paragraph: Node<'_>, len: usize) -> Block {
    let mut line_markers: Vec<_> = first_child_of_kind(paragraph, "inline")
        .map(line_marker_ranges)
        .unwrap_or_default()
        .into_iter()
        .chain(line_marker_ranges(paragraph))
        .collect();
    line_markers.sort_by_key(|marker| marker.start);
    Block {
        range: clamped(paragraph.byte_range(), len),
        line_markers,
    }
}

/// Whether no more than CommonMark's indent stands between the tag and its container's content
/// column, or its line's start on a lazy line, a tab running to the next stop.
fn opens_its_line(tag: usize, paragraph: &Block, bytes: &[u8]) -> bool {
    let markers = &paragraph.line_markers;
    let marker = first_ending_after(markers, tag)
        .checked_sub(1)
        .and_then(|before| markers.get(before));
    // Walked back over indent alone, so a long line of mentions costs no more than its length.
    let floor = paragraph
        .range
        .start
        .max(marker.map_or(0, |marker| marker.end));
    let mut indent_start = tag;
    let byte_before = |at: usize| bytes.get(at.checked_sub(1)?).copied();
    while indent_start > floor && byte_before(indent_start).is_some_and(is_indent) {
        indent_start -= 1;
    }
    if let Some(marker) = marker
        && indent_start == marker.end
    {
        // Not from the marker's end: a marker ending in a tab takes columns past the content.
        let tag_column = column(bytes, tag, marker.start);
        return tag_column.saturating_sub(content_column(bytes, paragraph.range.start))
            <= MAXIMUM_INDENT;
    }
    // The paragraph's first line, which the grammar would have read as code if indented.
    if indent_start == paragraph.range.start {
        return true;
    }
    byte_before(indent_start).is_some_and(is_line_break)
        && column(bytes, tag, indent_start) <= MAXIMUM_INDENT
}

/// Where the paragraph's first line's text starts, which its container's later lines share.
fn content_column(bytes: &[u8], paragraph_start: usize) -> usize {
    let before = bytes.get(..paragraph_start).unwrap_or(bytes);
    let line_start = before
        .iter()
        .rposition(|&byte| is_line_break(byte))
        .map_or(0, |offset| offset + 1);
    column(bytes, paragraph_start, line_start)
}

fn column(bytes: &[u8], index: usize, line_start: usize) -> usize {
    let line = bytes.get(line_start..index).unwrap_or_default();
    line.iter().fold(0, |column, &byte| {
        if byte == b'\t' {
            (column / TAB_STOP + 1) * TAB_STOP
        } else {
            column + 1
        }
    })
}

#[cfg(test)]
mod tests;
