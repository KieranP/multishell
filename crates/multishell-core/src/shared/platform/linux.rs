/// Unchanged: a Linux file name is its bytes, so two spellings are two files.
pub(crate) fn canonical_path_text(text: &str) -> String {
    text.to_owned()
}

/// Unchanged: no file saved here holds a path in another form.
pub(crate) fn saved_path_text(text: &str) -> String {
    text.to_owned()
}
