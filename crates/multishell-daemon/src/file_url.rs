//! The parts of a `file:` URL that programs in a pane write: this machine's
//! name for its host, and a percent-encoded path.

/// All host where there is no slash.
pub(crate) fn split_at_path(rest: &[u8]) -> (&[u8], &[u8]) {
    rest.split_at(
        rest.iter()
            .position(|&byte| byte == b'/')
            .unwrap_or(rest.len()),
    )
}

/// Asked each time, as a Mac renames itself on another network. uname's node
/// name is the one gethostname reads.
pub(crate) fn this_host_name() -> Vec<u8> {
    rustix::system::uname().nodename().to_bytes().to_vec()
}

/// A `%` not followed by two hex digits is kept as written.
pub(crate) fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let escaped = (text[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(text[index]);
                index += 1;
            }
        }
    }
    decoded
}
