//! A patch's description above its first file, as its grammar is given it: a line there starting
//! with a hunk's mark blanked, the grammar reading `- item` and `---` as removed lines.

use std::borrow::Cow;

use super::blank_lines;
use crate::bytes::lines;

/// `diff --git`, `diff -u` and the like, told from a line of prose opening with the word.
const DIFF_COMMAND_OPENING: &[u8] = b"diff -";
const OLD_FILE_OPENING: &[u8] = b"--- ";
const NEW_FILE_OPENING: &[u8] = b"+++ ";
const CONTEXT_OLD_FILE_OPENING: &[u8] = b"*** ";
const MISREAD_LINE_MARKS: &[u8] = b"+-<>!";

/// The same length, so every node's range is the source's; a diff with no file header is given
/// unchanged, its lines all hunk lines.
pub(super) fn input(source: &str) -> Cow<'_, str> {
    let bytes = source.as_bytes();
    let Some(description_end) = first_file_start(bytes).filter(|&start| start > 0) else {
        return Cow::Borrowed(source);
    };
    let (description, _) = bytes.split_at(description_end);
    let is_misread = |first: &u8| MISREAD_LINE_MARKS.contains(first);
    let misread: Vec<_> = lines(description)
        .filter(|line| description.get(line.start).is_some_and(is_misread))
        .collect();
    if misread.is_empty() {
        return Cow::Borrowed(source);
    }
    Cow::Owned(blank_lines(source, misread))
}

fn first_file_start(bytes: &[u8]) -> Option<usize> {
    lines(bytes)
        .find(|line| {
            opens_a_file(
                bytes.get(line.start..).unwrap_or_default(),
                bytes.get(line.end + 1..).unwrap_or_default(),
            )
        })
        .map(|line| line.start)
}

/// A `diff` line, or a unified or context diff's pair of file lines.
fn opens_a_file(line: &[u8], next_line: &[u8]) -> bool {
    line.starts_with(DIFF_COMMAND_OPENING)
        || line.starts_with(OLD_FILE_OPENING) && next_line.starts_with(NEW_FILE_OPENING)
        || line.starts_with(CONTEXT_OLD_FILE_OPENING) && next_line.starts_with(OLD_FILE_OPENING)
}

#[cfg(test)]
mod tests {
    use super::input;

    #[test]
    fn a_descriptions_bullets_and_rules_above_the_first_git_diff_are_blanked_at_the_same_length() {
        let patch =
            "Fix the parser\n\n- handle CRLF\n---\n+ note\n\ndiff --git a/x b/x\n-old\n+new\n";
        let blanked = input(patch);

        assert_eq!(blanked.len(), patch.len());
        assert!(blanked.starts_with("Fix the parser\n\n             \n   \n      \n\ndiff --git"));
        assert!(blanked.ends_with("-old\n+new\n"));
    }

    #[test]
    fn a_quilt_patchs_description_is_blanked_above_its_file_headers() {
        let patch = "Fix\n- item\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n";

        assert_eq!(
            input(patch),
            "Fix\n      \n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n"
        );
    }

    #[test]
    fn a_description_line_starting_with_the_word_diff_is_no_file() {
        let patch = "Fix\ndiff output is sorted\n- item\n--- a/x\n+++ b/x\n-old\n";

        assert_eq!(
            input(patch),
            "Fix\ndiff output is sorted\n      \n--- a/x\n+++ b/x\n-old\n"
        );
    }

    #[test]
    fn a_diff_with_no_line_misread_above_its_first_file_is_given_unchanged() {
        for diff in [
            "-old\n+new\n",
            "--- a/x\n+++ b/x\n-old\n",
            "commit 0123\nAuthor: A\n\n    - item\n\ndiff --git a/x b/x\n-old\n",
        ] {
            assert_eq!(input(diff), diff);
        }
    }
}
