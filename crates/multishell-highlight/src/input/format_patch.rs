//! A `git format-patch` email as its grammar is given it, each email's header, message and
//! signature blanked: the grammar reads a message's `- item` and the `-- ` as removed lines.

use std::borrow::Cow;

use super::blank_lines;
use crate::bytes::{index_where, is_line_break, lines};

/// The mbox line every format-patch email opens with; a hunk's lines never start with it.
const EMAIL_OPENING: &[u8] = b"From ";
const DIFF_OPENING: &[u8] = b"diff --git ";
/// The fixed date git's `From <sha>` line carries, which no real mailbox writes.
const GITS_MBOX_DATE: &[u8] = b" Mon Sep 17 00:00:00 2001";
const SIGNATURE_SEPARATOR: &[u8] = b"-- ";
const HUNK_LINE_MARKS: &[u8] = b" +-\\@";
/// `--attach` parts close on `--------------<version>--` and write no `-- ` signature.
const MIME_BOUNDARY_OPENING: &[u8] = b"--------------";

/// The same length, so every node's range is the source's.
pub(super) fn input(source: &str) -> Cow<'_, str> {
    let bytes = source.as_bytes();
    // An mbox of plain diffs has no `diff --git` line to end the blanking at; a cover letter
    // has none either, and its git date marks it.
    if !bytes.starts_with(EMAIL_OPENING)
        || !(holds_a_git_diff_line(bytes) || opens_with_gits_mbox_line(bytes))
    {
        return Cow::Borrowed(source);
    }
    Cow::Owned(blank_lines(source, lines_outside_the_diff(bytes)))
}

fn lines_outside_the_diff(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut outside = Vec::new();
    let mut is_outside_the_diff = false;
    for line in lines(bytes) {
        let text = bytes.get(line.clone()).unwrap_or_default();
        let next = bytes.get(line.end + 1..).unwrap_or_default();
        if text.starts_with(EMAIL_OPENING)
            || is_signature_separator(text, next)
            || is_mime_boundary(text)
        {
            is_outside_the_diff = true;
        } else if text.starts_with(DIFF_OPENING) {
            is_outside_the_diff = false;
        }
        if is_outside_the_diff {
            outside.push(line);
        }
    }
    outside
}

/// The whole shape, git's version between the dashes and a closing `--`, tells it from a
/// removed line of dashes; Apple's git writes `2.54.0 (Apple Git-157)`.
fn is_mime_boundary(line: &[u8]) -> bool {
    let Some(rest) = line.strip_prefix(MIME_BOUNDARY_OPENING) else {
        return false;
    };
    let (closed, _) = rest.split_at(index_where(rest, 0, is_line_break));
    closed.len() > 2 && closed.ends_with(b"--") && closed.first().is_some_and(u8::is_ascii_digit)
}

fn opens_with_gits_mbox_line(bytes: &[u8]) -> bool {
    let (first_line, _) = bytes.split_at(index_where(bytes, 0, |byte| byte == b'\n'));
    let dated = first_line.strip_suffix(b"\r").unwrap_or(first_line);
    dated.ends_with(GITS_MBOX_DATE)
}

/// By bytes, as a search for `\ndiff` misses one after a `\r`.
fn holds_a_git_diff_line(bytes: &[u8]) -> bool {
    lines(bytes)
        .filter_map(|line| bytes.get(line.start..))
        .any(|from_line| from_line.starts_with(DIFF_OPENING))
}

/// git's `-- ` above its version, told from a removed `- ` line by text following it that no
/// hunk or email starts with; an empty line may be a context line git wrote bare.
fn is_signature_separator(line: &[u8], next: &[u8]) -> bool {
    let Some(rest) = line.strip_prefix(SIGNATURE_SEPARATOR) else {
        return false;
    };
    if !rest.iter().all(|&byte| is_line_break(byte)) {
        return false;
    }
    match next.first() {
        Some(&first) if !is_line_break(first) => {
            !HUNK_LINE_MARKS.contains(&first)
                && !next.starts_with(DIFF_OPENING)
                && !next.starts_with(EMAIL_OPENING)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::input;

    const EMAIL: &str = "From 0123456789abcdef0123456789abcdef01234567 Mon Sep 17 00:00:00 2001
Subject: [PATCH] Fix

- Fix the parser
---
diff --git a/a b/a
-old
";

    fn is_blank(line: &str) -> bool {
        line.bytes().all(|byte| byte == b' ')
    }

    #[test]
    fn an_emails_head_is_blanked_up_to_its_first_diff_line_at_the_same_length() {
        let blanked = input(EMAIL);
        let lines: Vec<&str> = blanked.split('\n').collect();

        assert_eq!(blanked.len(), EMAIL.len());
        assert!(lines[..5].iter().all(|line| is_blank(line)));
        assert_eq!(lines[5], "diff --git a/a b/a");
        assert_eq!(lines[6], "-old");
    }

    #[test]
    fn each_email_of_a_series_has_its_head_blanked() {
        let series = format!("{EMAIL}{EMAIL}");
        let blanked = input(&series);

        assert!(!blanked.contains("Fix the parser"));
        assert_eq!(blanked.matches("-old").count(), 2);
    }

    #[test]
    fn an_emails_signature_is_blanked_and_the_hunk_before_it_kept() {
        let signed = format!("{EMAIL}-- \n2.43.0\n\n");
        let blanked = input(&signed);
        let lines: Vec<&str> = blanked.split('\n').collect();

        assert_eq!(lines[6], "-old");
        assert!(lines[8..].iter().all(|line| is_blank(line)));
    }

    #[test]
    fn a_removed_dash_line_inside_a_hunk_is_kept() {
        for hunk_end in [
            "-- \n+new\n",
            "-- \n\n+new\n",
            "-- \r\n\r\n+new\r\n",
            "-- \n",
        ] {
            let email = EMAIL.replace("-old\n", &format!("-old\n{hunk_end}"));

            assert!(
                input(&email).ends_with(&format!("-old\n{hunk_end}")),
                "{hunk_end:?}"
            );
        }
    }

    #[test]
    fn a_removed_dash_line_ending_an_unsigned_email_of_a_series_is_kept() {
        let unsigned = EMAIL.replace("-old\n", "-old\n-- \n");

        assert!(input(&format!("{unsigned}{EMAIL}")).contains("-old\n-- \n"));
    }

    #[test]
    fn a_message_line_starting_with_diff_keeps_the_head_blanked() {
        let email = EMAIL.replace(
            "\n- Fix the parser",
            "\ndiff output now sorts paths\n- Fix the parser",
        );

        assert!(!input(&email).contains("Fix the parser"));
    }

    #[test]
    fn an_email_with_windows_line_endings_has_its_head_blanked() {
        let email = EMAIL.replace('\n', "\r\n");

        assert!(!input(&email).contains("Fix the parser"));
    }

    #[test]
    fn a_cover_letter_with_no_diff_is_blanked_whole() {
        let letter = "From 0000000000000000000000000000000000000000 Mon Sep 17 00:00:00 2001
Subject: [PATCH 0/2] Parser fixes

- fixes the parser
-- \n2.43.0
";

        assert!(
            input(letter)
                .bytes()
                .all(|byte| byte == b' ' || byte == b'\n')
        );
    }

    #[test]
    fn an_attached_patchs_closing_boundary_is_blanked_and_its_hunk_kept() {
        for version in ["2.56.1", "2.54.0 (Apple Git-157)"] {
            let attached = format!("{EMAIL}\n--------------{version}--\n\n");
            let blanked = input(&attached);

            assert!(blanked.contains("-old\n"));
            assert!(!blanked.contains(version), "{version}");
        }
    }

    #[test]
    fn a_removed_line_of_dashes_and_a_version_inside_a_hunk_is_kept() {
        let email = EMAIL.replace("-old\n", "--------------1.2.0\n-old\n+new\n");

        assert!(input(&email).ends_with("--------------1.2.0\n-old\n+new\n"));
    }

    #[test]
    fn a_removed_rule_of_dashes_inside_a_hunk_is_kept() {
        let email = EMAIL.replace("-old\n", "-old\n---------------\n");

        assert!(input(&email).ends_with("-old\n---------------\n"));
    }

    #[test]
    fn a_mailbox_with_no_git_diff_is_given_unchanged() {
        let mailbox = "From jane Tue Mar  4 10:00:00 2025\n\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n";

        assert_eq!(input(mailbox), mailbox);
    }

    #[test]
    fn a_diff_that_is_no_email_is_given_unchanged() {
        for diff in [
            "--- a/x\n+++ b/x\n@@ -1 +1 @@\n- Fix\n",
            "diff --git a/x b/x\n-From here\n",
        ] {
            assert_eq!(input(diff), diff);
        }
    }
}
