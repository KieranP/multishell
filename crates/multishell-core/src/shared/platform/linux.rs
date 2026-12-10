/// Unchanged: a Linux file name is its bytes, so two spellings are two files.
pub fn canonical_path_text(text: &str) -> String {
    text.to_owned()
}

/// Unchanged: there was no Swift build on Linux to stay compatible with.
pub fn foundation_path_text(text: &str) -> String {
    text.to_owned()
}
