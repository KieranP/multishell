//! One file's `git diff-index -p` with every line in context, read into rows,
//! and the changes the index holds marked staged.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::text_decoding::TextEncoding;

const SECTION_HEADER: &[u8] = b"diff --git ";
const BYTE_ORDER_MARK: char = '\u{feff}';

/// What a row of a file tab is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Added,
    Context,
    Removed,
}

/// A line of the file on disk, or one the committed side had that the file no
/// longer does. Numbers count from one in their side's file.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: LineKind,
    /// On the committed side; `None` for an added line.
    pub old_number: Option<u32>,
    /// In the file on disk; `None` for a removed line.
    pub new_number: Option<u32>,
    /// Without its line ending, a CRLF's `\r` dropped with it.
    pub text: String,
    /// The change is in the index as well as on disk, drawn hollow in the gutter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_staged: bool,
}

impl DiffLine {
    pub fn new(
        kind: LineKind,
        old_number: Option<u32>,
        new_number: Option<u32>,
        text: &str,
    ) -> DiffLine {
        DiffLine {
            kind,
            old_number,
            new_number,
            text: text.to_owned(),
            is_staged: false,
        }
    }
}

/// What one file's patch says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParsedPatch {
    /// git calls it binary, from its bytes or a `-diff` attribute.
    Binary,
    Lines(Vec<DiffLine>),
    /// Headers and no hunk: only the mode changed.
    ModeOnly,
    /// Nothing printed: as the committed side has it, or untracked.
    Unchanged,
}

pub(crate) fn parse(patch: &[u8], encoding: TextEncoding) -> ParsedPatch {
    if patch.is_empty() {
        return ParsedPatch::Unchanged;
    }
    let mut lines = Vec::new();
    let mut in_hunk = false;
    let mut has_mode_change = false;
    let (mut old_number, mut new_number) = (0u32, 0u32);
    for raw in patch.split(|byte| *byte == b'\n') {
        if !in_hunk {
            let header = String::from_utf8_lossy(raw);
            if header.starts_with("Binary files ") || header == "GIT binary patch" {
                return ParsedPatch::Binary;
            }
            if header.starts_with("old mode ") {
                has_mode_change = true;
            }
            if let Some(start) = hunk_start(&header) {
                (old_number, new_number) = start;
                in_hunk = true;
            }
            continue;
        }
        // A type change, a file swapped for a link, prints a second section.
        if raw.starts_with(SECTION_HEADER) {
            in_hunk = false;
            continue;
        }
        let Some((&marker, rest)) = raw.split_first() else {
            continue;
        };
        let is_first_of_its_side =
            (marker != b'+' && old_number == 1) || (marker != b'-' && new_number == 1);
        let mut text = encoding.decode_line(rest);
        if is_first_of_its_side && text.starts_with(BYTE_ORDER_MARK) {
            text.remove(0);
        }
        match marker {
            b' ' => {
                lines.push(DiffLine::new(
                    LineKind::Context,
                    Some(old_number),
                    Some(new_number),
                    &text,
                ));
                old_number += 1;
                new_number += 1;
            }
            b'-' => {
                lines.push(DiffLine::new(
                    LineKind::Removed,
                    Some(old_number),
                    None,
                    &text,
                ));
                old_number += 1;
            }
            b'+' => {
                lines.push(DiffLine::new(
                    LineKind::Added,
                    None,
                    Some(new_number),
                    &text,
                ));
                new_number += 1;
            }
            // `\ No newline at end of file`, or the next hunk's header.
            _ => {
                if let Some(start) = hunk_start(&String::from_utf8_lossy(raw)) {
                    (old_number, new_number) = start;
                }
            }
        }
    }
    match (lines.is_empty(), has_mode_change) {
        (false, _) => ParsedPatch::Lines(lines),
        (true, true) => ParsedPatch::ModeOnly,
        (true, false) => ParsedPatch::Unchanged,
    }
}

/// `@@ -1,3 +1,4 @@`, or `-0,0` for an empty side, whose first line is still
/// numbered one.
fn hunk_start(header: &str) -> Option<(u32, u32)> {
    let rest = header.strip_prefix("@@ -")?;
    let mut fields = rest.split(' ');
    let old = fields.next()?;
    let new = fields.next()?.strip_prefix('+')?;
    let number = |field: &str| field.split(',').next()?.parse::<u32>().ok();
    Some((number(old)?.max(1), number(new)?.max(1)))
}

/// Each line of `text` a row of `kind`, a final newline closing the last row
/// rather than opening another.
pub(crate) fn plain_lines(text: &str, kind: LineKind) -> Vec<DiffLine> {
    let mut parts: Vec<&str> = text.split('\n').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    parts
        .into_iter()
        .zip(1u32..)
        .map(|(part, number)| {
            let part = part.strip_suffix('\r').unwrap_or(part);
            let old = (kind == LineKind::Context).then_some(number);
            DiffLine::new(kind, old, Some(number), part)
        })
        .collect()
}

/// Where an addition sits: the committed line it comes before, and its text.
#[derive(PartialEq, Eq, Hash)]
struct Addition {
    before_old_line: u32,
    text: String,
}

/// Marks the changes on disk the index holds too, matched across the two diffs
/// against `HEAD`, which one algorithm made so an edit splits alike in both.
pub(crate) fn marking_staged(working: Vec<DiffLine>, staged: &[DiffLine]) -> Vec<DiffLine> {
    let staged_removals: HashSet<u32> = staged
        .iter()
        .filter(|line| line.kind == LineKind::Removed)
        .filter_map(|line| line.old_number)
        .collect();
    let mut staged_additions: HashMap<Addition, usize> = HashMap::new();
    for addition in additions(staged) {
        *staged_additions.entry(addition).or_default() += 1;
    }
    let mut next_old_line = 1;
    working
        .into_iter()
        .map(|mut line| {
            match line.kind {
                LineKind::Context => {
                    next_old_line = line.old_number.unwrap_or(next_old_line) + 1;
                }
                LineKind::Removed => {
                    next_old_line = line.old_number.unwrap_or(next_old_line) + 1;
                    line.is_staged = line
                        .old_number
                        .is_some_and(|number| staged_removals.contains(&number));
                }
                LineKind::Added => {
                    let addition = Addition {
                        before_old_line: next_old_line,
                        text: line.text.clone(),
                    };
                    if let Some(count) = staged_additions.get_mut(&addition)
                        && *count > 0
                    {
                        *count -= 1;
                        line.is_staged = true;
                    }
                }
            }
            line
        })
        .collect()
}

fn additions(lines: &[DiffLine]) -> Vec<Addition> {
    let mut next_old_line = 1;
    let mut found = Vec::new();
    for line in lines {
        if line.kind == LineKind::Added {
            found.push(Addition {
                before_old_line: next_old_line,
                text: line.text.clone(),
            });
        } else {
            next_old_line = line.old_number.unwrap_or(next_old_line) + 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::LineKind::*;
    use super::*;

    fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
        DiffLine::new(kind, old, new, text)
    }

    fn parsed(patch: &str) -> ParsedPatch {
        parse(patch.as_bytes(), TextEncoding::Utf8)
    }

    #[test]
    fn each_line_keeps_its_kind_and_both_numbers() {
        let patch = "diff --git a/a.txt b/a.txt\nindex 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n\
                     @@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three\n";

        assert_eq!(
            parsed(patch),
            ParsedPatch::Lines(vec![
                line(Context, Some(1), Some(1), "one"),
                line(Removed, Some(2), None, "two"),
                line(Added, None, Some(2), "TWO"),
                line(Context, Some(3), Some(3), "three"),
            ])
        );
    }

    #[test]
    fn a_new_files_empty_side_still_numbers_from_one_and_the_no_newline_mark_is_no_row() {
        let patch =
            "--- /dev/null\n+++ b/n.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n\\ No newline at end of file\n";

        assert_eq!(
            parsed(patch),
            ParsedPatch::Lines(vec![
                line(Added, None, Some(1), "a"),
                line(Added, None, Some(2), "b"),
            ])
        );
    }

    #[test]
    fn a_carriage_return_is_not_shown_and_a_header_lookalike_in_the_file_is_text() {
        let patch = "@@ -1,2 +1,2 @@\n x\r\n-@@ -9 +9 @@\n+--- b/z\n";

        assert_eq!(
            parsed(patch),
            ParsedPatch::Lines(vec![
                line(Context, Some(1), Some(1), "x"),
                line(Removed, Some(2), None, "@@ -9 +9 @@"),
                line(Added, None, Some(2), "--- b/z"),
            ])
        );
    }

    #[test]
    fn a_byte_order_mark_is_dropped_from_each_sides_first_line_alone() {
        let patch = "@@ -1,3 +1,3 @@\n-\u{feff}one\n+\u{feff}ONE\n \u{feff}two\n";
        assert_eq!(
            parsed(patch),
            ParsedPatch::Lines(vec![
                line(Removed, Some(1), None, "one"),
                line(Added, None, Some(1), "ONE"),
                line(Context, Some(2), Some(2), "\u{feff}two"),
            ])
        );

        let untouched = "@@ -1,2 +1,2 @@\n \u{feff}one\n-two\n+TWO\n";
        let ParsedPatch::Lines(lines) = parsed(untouched) else {
            panic!("no lines");
        };
        assert_eq!(lines[0].text, "one");
    }

    #[test]
    fn a_binary_a_mode_only_and_an_empty_patch_say_so() {
        assert_eq!(
            parsed("diff --git a/i b/i\nBinary files a/i and b/i differ\n"),
            ParsedPatch::Binary
        );
        assert_eq!(
            parsed("diff --git a/s b/s\nold mode 100644\nnew mode 100755\n"),
            ParsedPatch::ModeOnly
        );
        assert_eq!(parsed(""), ParsedPatch::Unchanged);
    }

    #[test]
    fn a_line_is_decoded_in_the_files_own_encoding() {
        let patch = b"@@ -1 +1 @@\n+caf\xe9\n";

        assert_eq!(
            parse(patch, TextEncoding::Windows1252),
            ParsedPatch::Lines(vec![line(Added, None, Some(1), "café")])
        );
    }

    #[test]
    fn a_file_swapped_for_a_symlink_reads_as_its_two_sections_rows_alone() {
        let patch = "diff --git a/tc.txt b/tc.txt\ndeleted file mode 100644\nindex 1..0\n\
                     --- a/tc.txt\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-one\n-two\n\
                     diff --git a/tc.txt b/tc.txt\nnew file mode 120000\nindex 0..2\n\
                     --- /dev/null\n+++ b/tc.txt\n@@ -0,0 +1 @@\n+clean.txt\n\
                     \\ No newline at end of file\n";

        let ParsedPatch::Lines(lines) = parsed(patch) else {
            panic!("no rows");
        };
        let texts: Vec<&str> = lines.iter().map(|it| it.text.as_str()).collect();
        let kinds: Vec<LineKind> = lines.iter().map(|it| it.kind).collect();
        assert_eq!(texts, ["one", "two", "clean.txt"]);
        assert_eq!(kinds, [Removed, Removed, Added]);
    }

    #[test]
    fn a_change_the_index_holds_is_staged_and_one_made_since_is_not() {
        let working = vec![
            line(Removed, Some(1), None, "a"),
            line(Added, None, Some(1), "A"),
            line(Context, Some(2), Some(2), "b"),
            line(Removed, Some(3), None, "c"),
            line(Added, None, Some(3), "new"),
        ];
        let staged = [
            line(Removed, Some(1), None, "a"),
            line(Added, None, Some(1), "A"),
            line(Context, Some(2), Some(2), "b"),
            line(Context, Some(3), Some(3), "c"),
        ];

        let marked: Vec<bool> = marking_staged(working, &staged)
            .iter()
            .map(|it| it.is_staged)
            .collect();

        assert_eq!(marked, [true, true, false, false, false]);
    }

    #[test]
    fn the_same_text_added_elsewhere_is_not_taken_for_the_staged_line() {
        let working = vec![
            line(Added, None, Some(1), "x"),
            line(Context, Some(1), Some(2), "keep"),
            line(Added, None, Some(3), "x"),
        ];
        let staged = [
            line(Context, Some(1), Some(1), "keep"),
            line(Added, None, Some(2), "x"),
        ];

        let marked: Vec<bool> = marking_staged(working, &staged)
            .iter()
            .map(|it| it.is_staged)
            .collect();

        assert_eq!(marked, [false, false, true]);
    }

    #[test]
    fn plain_text_is_a_row_a_line_and_a_last_newline_opens_none() {
        let lines = plain_lines("a\r\nb\n", Context);

        assert_eq!(
            lines,
            [
                line(Context, Some(1), Some(1), "a"),
                line(Context, Some(2), Some(2), "b")
            ]
        );
        assert_eq!(plain_lines("x", Added), [line(Added, None, Some(1), "x")]);
    }
}
