//! Whether git would call a file's bytes binary.

const BINARY_CHECKED_BYTES: usize = 8000;

/// git's own test: a zero byte near the start.
pub fn is_binary(bytes: &[u8]) -> bool {
    let checked = bytes.get(..BINARY_CHECKED_BYTES).unwrap_or(bytes);
    checked.contains(&0)
}
