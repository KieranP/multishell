//! The marks an agent puts before its terminal's title to say what it is doing.

use std::ops::RangeInclusive;

use unicode_segmentation::UnicodeSegmentation;

/// Claude Code's `✳` and Gemini CLI 0.66's `✋ ⏲ ◇ ✦`, matched by first scalar
/// so an emoji form's variation selector rides along.
const STATUS_GLYPHS: [char; 5] = ['✳', '✋', '⏲', '◇', '✦'];
/// Spinner frames: braille, and Claude Code 2.1.337's working `◐ ◑`.
const SPINNER_FRAMES: [RangeInclusive<char>; 2] =
    ['\u{2800}'..='\u{28FF}', '\u{25D0}'..='\u{25D1}'];

pub fn without_status_glyph(title: &str) -> &str {
    let mut graphemes = title.graphemes(true);
    let Some(first) = graphemes.next() else {
        return title;
    };
    let rest = graphemes.as_str();
    let is_status_glyph = first.chars().next().is_some_and(|scalar| {
        STATUS_GLYPHS.contains(&scalar)
            || SPINNER_FRAMES.iter().any(|frames| frames.contains(&scalar))
    });
    if !is_status_glyph || !rest.starts_with(char::is_whitespace) {
        return title;
    }
    rest.trim_start()
}
