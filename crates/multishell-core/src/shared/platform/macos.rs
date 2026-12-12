use unicode_normalization::UnicodeNormalization;

/// Composed: Foundation wrote paths decomposed and git prints them composed,
/// and the volume treats both as one name, so ids agree only once composed.
pub fn canonical_path_text(text: &str) -> String {
    text.nfc().collect()
}

/// Decomposed, as Foundation spelled every path it handed the Swift build, so
/// a name that build derived from a path, such as a review file's, is found.
pub fn foundation_path_text(text: &str) -> String {
    text.nfd().collect()
}
