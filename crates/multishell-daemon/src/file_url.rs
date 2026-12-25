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
