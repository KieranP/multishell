use std::ops::Range;

/// `text` with each range written as what comes with it. The ranges rise and none overlap;
/// an empty one inserts.
pub(crate) fn with_replacements<S: AsRef<str>>(
    text: &str,
    replacements: impl IntoIterator<Item = (Range<usize>, S)>,
) -> String {
    let mut written = String::with_capacity(text.len());
    let mut copied = 0;
    for (range, replacement) in replacements {
        written.push_str(text.get(copied..range.start).unwrap_or_default());
        written.push_str(replacement.as_ref());
        copied = range.end;
    }
    written + text.get(copied..).unwrap_or_default()
}
