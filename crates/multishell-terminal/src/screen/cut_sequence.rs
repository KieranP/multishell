//! An escape sequence that the end of a pane's output cut short, for a reader to join to the rest.

use super::ESCAPE;

const LONGEST_CUT: usize = 16;

/// The end of `output` where a sequence begun with `start` may go on, empty where none may.
/// `parameter_of` leaves what must be digits alone, of all that came after `start`.
pub(super) fn cut_sequence<'output>(
    output: &'output [u8],
    start: &[u8],
    parameter_of: impl Fn(&[u8]) -> &[u8],
) -> &'output [u8] {
    let last = output.len().saturating_sub(LONGEST_CUT);
    let end = output.get(last..).unwrap_or_default();
    let Some(at) = memchr::memrchr(ESCAPE, end) else {
        return &[];
    };
    let sequence = end.get(at..).unwrap_or_default();
    let is_cut_short = match sequence.strip_prefix(start) {
        Some(rest) => parameter_of(rest).iter().all(u8::is_ascii_digit),
        None => start.starts_with(sequence),
    };
    if is_cut_short { sequence } else { &[] }
}
