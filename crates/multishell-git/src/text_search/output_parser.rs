//! `git grep --null -n --color=always` read as it comes: `path NUL line NUL
//! text LF` records. See docs/design/files/project-search.md.

use std::ops::Range;

use multishell_core::shared::text::without_byte_order_mark;
use unicode_normalization::char::is_combining_mark;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use super::hit::TextSearchHit;

const ESCAPE: u8 = 0x1B;
/// `color.grep.match=reverse`, which the search sets.
const MATCH_START: &[u8] = b"\x1b[7m";
const MATCH_END: &[u8] = b"\x1b[m";

pub(super) struct OutputParser {
    matches_whole_word: bool,
    /// The bytes of a record not yet whole.
    pending: Vec<u8>,
}

impl OutputParser {
    pub(super) fn new(matches_whole_word: bool) -> OutputParser {
        OutputParser {
            matches_whole_word,
            pending: Vec::new(),
        }
    }

    /// Each whole record in `chunk` and those before it, its path and line. A
    /// record cut off by a stop is never handed back.
    pub(super) fn feed(&mut self, chunk: &[u8]) -> Vec<(String, TextSearchHit)> {
        self.pending.extend_from_slice(chunk);
        // Every record ends at a newline, so a minified line is scanned once
        // it ends rather than once per chunk.
        if !chunk.contains(&b'\n') {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let mut start = 0;
        while let Some(record) = record_at(&self.pending, start) {
            start = record.next;
            let bytes_in = |range: Range<usize>| self.pending.get(range).unwrap_or_default();
            let path = String::from_utf8_lossy(bytes_in(record.path)).into_owned();
            let Some(line) = std::str::from_utf8(bytes_in(record.line))
                .ok()
                .and_then(|it| it.parse::<usize>().ok())
            else {
                continue;
            };
            let (mut text, mut matches) = line_text(bytes_in(record.text));
            if line == 1 {
                (text, matches) = dropping_byte_order_mark(text, matches);
            }
            if self.matches_whole_word && !matches.is_empty() {
                matches.retain(|it| is_whole_word(&text, it));
                if matches.is_empty() {
                    continue;
                }
            }
            hits.push((path, TextSearchHit::new(line, text, matches)));
        }
        self.pending.drain(..start);
        hits
    }
}

struct Record {
    path: Range<usize>,
    line: Range<usize>,
    text: Range<usize>,
    next: usize,
}

/// The path ends at the first NUL, so a name holding a newline still parses;
/// the text, which git never splits, at the newline after the second.
fn record_at(data: &[u8], start: usize) -> Option<Record> {
    let find = |from: usize, byte: u8| {
        data.get(from..)?
            .iter()
            .position(|it| *it == byte)
            .map(|at| from + at)
    };
    let path_end = find(start, 0)?;
    let line_end = find(path_end + 1, 0)?;
    let text_end = find(line_end + 1, b'\n')?;
    Some(Record {
        path: start..path_end,
        line: path_end + 1..line_end,
        text: line_end + 1..text_end,
        next: text_end + 1,
    })
}

/// The text without git's colour, and each match in bytes of it. A CRLF
/// file's carriage return is dropped, as a file tab drops it.
pub(super) fn line_text(bytes: &[u8]) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut matches = Vec::new();
    let mut match_started_at: Option<usize> = None;
    let mut segment_start = 0;
    let mut index = 0;
    let segment = |range: Range<usize>| {
        let segment = bytes.get(range).unwrap_or_default();
        String::from_utf8_lossy(segment)
    };
    while let Some(rest) = bytes.get(index..).filter(|it| !it.is_empty()) {
        if rest.first() != Some(&ESCAPE) {
            index += 1;
            continue;
        }
        if match_started_at.is_none() && rest.starts_with(MATCH_START) {
            text.push_str(&segment(segment_start..index));
            match_started_at = Some(text.len());
            index += MATCH_START.len();
        } else if let Some(started) = match_started_at
            && rest.starts_with(MATCH_END)
        {
            text.push_str(&segment(segment_start..index));
            if text.len() > started {
                matches.push(started..text.len());
            }
            match_started_at = None;
            index += MATCH_END.len();
        } else {
            index += 1;
            continue;
        }
        segment_start = index;
    }
    text.push_str(&segment(segment_start..bytes.len()));
    if let Some(started) = match_started_at
        && text.len() > started
    {
        matches.push(started..text.len());
    }
    if text.ends_with('\r') {
        text.pop();
        let length = text.len();
        matches = matches
            .into_iter()
            .map(|it| it.start.min(length)..it.end.min(length))
            .filter(|it| !it.is_empty())
            .collect();
    }
    (text, matches)
}

/// A file tab drops a UTF-8 byte-order mark, which git keeps at line 1's
/// start, so the columns match the tab's.
fn dropping_byte_order_mark(
    text: String,
    matches: Vec<Range<usize>>,
) -> (String, Vec<Range<usize>>) {
    let rest = without_byte_order_mark(&text);
    let width = text.len() - rest.len();
    if width == 0 {
        return (text, matches);
    }
    let matches = matches
        .into_iter()
        .map(|it| it.start.saturating_sub(width)..it.end.saturating_sub(width))
        .filter(|it| !it.is_empty())
        .collect();
    (rest.to_owned(), matches)
}

/// Whether no letter, digit, mark or `_` touches either end of `range`. git's
/// `-w` asks the bytes alone, so `caf` matched inside `café`.
fn is_whole_word(text: &str, range: &Range<usize>) -> bool {
    // `is_numeric` also takes `²` and `½`, which are part of no word.
    let is_decimal_digit =
        |character: char| character.general_category() == GeneralCategory::DecimalNumber;
    let is_word = |character: char| {
        character.is_alphabetic()
            || is_decimal_digit(character)
            || character == '_'
            || is_combining_mark(character)
    };
    let before = text
        .get(..range.start)
        .and_then(|it| it.chars().next_back());
    let after = text.get(range.end..).and_then(|it| it.chars().next());
    !before.is_some_and(is_word) && !after.is_some_and(is_word)
}
