use unicode_normalization::UnicodeNormalization;

/// Composed: a saved file may hold a path decomposed and git prints it composed,
/// and the volume treats both as one name, so ids agree only once composed.
pub(crate) fn canonical_path_text(text: &str) -> String {
    text.nfc().collect()
}

/// Decomposed, as a saved review file holds its worktree's path and is named
/// for it, so that the file is found.
pub(crate) fn saved_path_text(text: &str) -> String {
    text.nfd().collect()
}
