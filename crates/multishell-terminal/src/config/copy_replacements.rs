//! `clipboard-codepoint-map`: characters the clipboard gets as others.

use std::ops::RangeInclusive;

use super::code_points::{code_point, code_point_ranges};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopyReplacements(Vec<CopyReplacement>);

#[derive(Clone, Debug, PartialEq)]
struct CopyReplacement {
    code_points: RangeInclusive<u32>,
    copied_as: String,
}

impl CopyReplacements {
    /// `U+2500-U+257F=U+002D`, or text in place of the second code point.
    pub(super) fn apply(&mut self, line: &str) -> Option<()> {
        let (ranges, replacement) = line.split_once('=')?;
        let replacement = replacement.trim();
        let copied_as = match replacement.starts_with("U+") {
            true => char::from_u32(code_point(replacement)?)?.to_string(),
            false => replacement.to_owned(),
        };
        let ranges = code_point_ranges(ranges)?;
        self.0
            .extend(ranges.into_iter().map(|code_points| CopyReplacement {
                code_points,
                copied_as: copied_as.clone(),
            }));
        Some(())
    }

    /// The latest line naming a character wins. A line break is no character
    /// of the terminal's, so none is replaced.
    pub(crate) fn applied_to(&self, text: String) -> String {
        if self.0.is_empty() {
            return text;
        }
        let mut copied = String::with_capacity(text.len());
        for character in text.chars() {
            let replacement = self
                .0
                .iter()
                .rev()
                .find(|it| it.code_points.contains(&u32::from(character)))
                .filter(|_| character != '\n');
            match replacement {
                Some(replacement) => copied.push_str(&replacement.copied_as),
                None => copied.push(character),
            }
        }
        copied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(lines: &[&str], text: &str) -> String {
        let mut replacements = CopyReplacements::default();
        for line in lines {
            let _refused = replacements.apply(line);
        }
        replacements.applied_to(text.to_owned())
    }

    #[test]
    fn a_character_is_copied_as_another_as_text_or_not_at_all() {
        assert_eq!(copied(&["U+2500=U+002D"], "a──b"), "a--b");
        assert_eq!(copied(&["U+03A3 = SUM"], "Σ x"), "SUM x");
        assert_eq!(copied(&["U+2500-U+2502,U+41=|"], "─│A┌"), "|||┌");
        assert_eq!(copied(&["U+2500="], "a─b"), "ab");
    }

    #[test]
    fn the_later_of_two_lines_naming_a_character_wins() {
        let lines = ["U+2500-U+257F=+", "U+2500=-"];
        assert_eq!(copied(&lines, "┌─"), "+-");
    }

    #[test]
    fn a_line_ghostty_refuses_replaces_nothing() {
        let lines = ["U+41", "41=x", "U+42-U+41=x", "U+41,=x", "U+41=U+zz"];
        assert_eq!(copied(&lines, "AB"), "AB");
    }

    #[test]
    fn a_range_over_the_line_break_leaves_the_lines_apart() {
        assert_eq!(copied(&["U+0-U+1F=?"], "a\n\tb"), "a\n?b");
    }
}
