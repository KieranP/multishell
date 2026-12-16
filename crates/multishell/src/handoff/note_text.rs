//! What a note says: an introduction, then each item under a heading.

use std::fmt::Write;

use multishell_core::shared::text::portable_name;

/// A name every disk takes, with the stem and extension beside it.
const LONGEST_WORKTREE_NAME: usize = 200;

/// One item: what it is about, the code it quotes and what to do.
#[derive(Debug, PartialEq)]
pub(crate) struct NoteEntry {
    /// A file and its lines, or the name of what has no file, such as a check.
    pub(crate) heading: String,
    /// Said before the quote, such as that the lines have moved on.
    pub(crate) caveat: Option<String>,
    pub(crate) quote: Vec<String>,
    pub(crate) text: String,
}

pub(crate) fn note_file_name(stem: &str, worktree_name: &str) -> String {
    let worktree = portable_name(worktree_name, LONGEST_WORKTREE_NAME);
    format!("{stem}-{worktree}.md")
}

/// Code is indented rather than fenced, so a quoted line holding a fence
/// cannot end the block.
pub(crate) fn note_text(introduction: &str, entries: &[NoteEntry]) -> String {
    let mut note = format!("{introduction}\n");
    for entry in entries {
        let _infallible = writeln!(note, "\n## {}", entry.heading);
        if let Some(caveat) = &entry.caveat {
            let _infallible = writeln!(note, "\n{caveat}");
        }
        if !entry.quote.is_empty() {
            note.push('\n');
        }
        for line in &entry.quote {
            let _infallible = writeln!(note, "    {line}");
        }
        let _infallible = writeln!(note, "\n{}", entry.text);
    }
    note
}
