//! The characters a `-codepoint-map` line is about, as Ghostty writes them.

use std::ops::RangeInclusive;

use super::value::hex_number;

/// `U+E000-U+F8FF,U+2500`.
pub(super) fn code_point_ranges(text: &str) -> Option<Vec<RangeInclusive<u32>>> {
    text.split(',').map(code_point_range).collect()
}

fn code_point_range(text: &str) -> Option<RangeInclusive<u32>> {
    let (start, end) = text.split_once('-').unwrap_or((text, text));
    let (start, end) = (code_point(start)?, code_point(end)?);
    (start <= end).then_some(start..=end)
}

/// `U+2500`.
pub(super) fn code_point(text: &str) -> Option<u32> {
    hex_number(text.trim().strip_prefix("U+")?)
}
