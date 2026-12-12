//! One line that matched, and a file's lines.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// Lines are kept to this many UTF-16 units, as the Swift app kept them, so a
/// minified file's line stays small.
const SHOWN_LIMIT: usize = 1_000;
/// Kept before the first match where a line is cut, so it reads in context.
const LEAD_BEFORE_MATCH: usize = 100;

/// Offsets are in bytes of `text`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSearchHit {
    /// From 1, as git counts.
    pub line: usize,
    pub text: String,
    /// Where `text` starts in the whole line.
    pub text_offset: usize,
    /// In order; one running past the cut ends at it.
    pub matches: Vec<Range<usize>>,
    /// Every match on the whole line, those cut away included. A line git
    /// lists with none coloured, an expression matching empty text, counts one.
    pub match_count: usize,
    pub is_cut_at_start: bool,
    pub is_cut_at_end: bool,
}

impl TextSearchHit {
    /// Cut to `SHOWN_LIMIT` UTF-16 units around the first match, never inside
    /// a character.
    pub(crate) fn new(line: usize, text: String, matches: Vec<Range<usize>>) -> TextSearchHit {
        let match_count = matches.len().max(1);
        let length = utf16_length(&text);
        if length <= SHOWN_LIMIT {
            return TextSearchHit {
                line,
                text,
                text_offset: 0,
                matches,
                match_count,
                is_cut_at_start: false,
                is_cut_at_end: false,
            };
        }
        let first_match = matches.first().map_or(0, |it| it.start);
        let wanted = utf16_length(&text[..first_match]).saturating_sub(LEAD_BEFORE_MATCH);
        let (start, start_in_utf16) = boundary_at_or_after(&text, wanted);
        let (end, _) = boundary_at_or_before(&text, (start_in_utf16 + SHOWN_LIMIT).min(length));
        let matches = matches
            .iter()
            .filter_map(|it| {
                let kept = it.start.clamp(start, end)..it.end.clamp(start, end);
                (!kept.is_empty()).then(|| kept.start - start..kept.end - start)
            })
            .collect();
        TextSearchHit {
            line,
            is_cut_at_start: start > 0,
            is_cut_at_end: end < text.len(),
            text: text[start..end].to_owned(),
            text_offset: start,
            matches,
            match_count,
        }
    }
}

fn utf16_length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The first character boundary at or past `units`, in bytes and units.
fn boundary_at_or_after(text: &str, units: usize) -> (usize, usize) {
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        if counted >= units {
            return (byte, counted);
        }
        counted += character.len_utf16();
    }
    (text.len(), counted)
}

/// The last character boundary at or before `units`, in bytes and units.
fn boundary_at_or_before(text: &str, units: usize) -> (usize, usize) {
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        let next = counted + character.len_utf16();
        if next > units {
            return (byte, counted);
        }
        counted = next;
    }
    (text.len(), counted)
}

/// A file's matching lines, in line order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSearchFileHits {
    /// Relative to the worktree.
    pub path: String,
    pub hits: Vec<TextSearchHit>,
}

impl TextSearchFileHits {
    pub fn match_count(&self) -> usize {
        self.hits.iter().map(|hit| hit.match_count).sum()
    }
}
