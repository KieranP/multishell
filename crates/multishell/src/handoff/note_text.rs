//! What a note says: an introduction, then each item under a heading.

use std::fmt::Write;

use multishell_core::model::worktree::{are_one_commit, short_commit};
use multishell_core::shared::printable_text::printable;
use multishell_core::shared::text::portable_name;

use crate::words::t;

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

/// Others name a check, a job and a file, and a name may hold a line break.
pub(crate) fn in_one_line(text: &str) -> String {
    printable(text).replace('\n', " ")
}

/// Without saying which is ahead: either may be.
pub(crate) fn other_commit_caveat(ran_on: &str, local_tip: Option<&str>) -> Option<String> {
    local_tip.filter(|it| !are_one_commit(it, ran_on))?;
    let commit = short_commit(ran_on);
    Some(t!("handoff-ran-on-other-commit", commit = commit))
}

/// `None` where the whole text is quoted.
pub(crate) fn cut_lines_caveat(count: usize) -> Option<String> {
    (count > 0).then(|| t!("handoff-earlier-lines-cut", count = count))
}

pub(crate) fn joined_caveats(caveats: &[String]) -> Option<String> {
    (!caveats.is_empty()).then(|| caveats.join(" "))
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
