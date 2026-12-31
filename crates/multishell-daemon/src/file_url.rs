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

/// No host, `localhost`, or this machine's name with its `.local` or without.
pub(crate) fn is_this_machine(host: &[u8]) -> bool {
    names_the_machine(host, &this_host_name())
}

fn names_the_machine(host: &[u8], name: &[u8]) -> bool {
    let (host, name) = (host.to_ascii_lowercase(), name.to_ascii_lowercase());
    let is_short_name = name
        .strip_suffix(b".local")
        .is_some_and(|short| short == host);
    host.is_empty() || host == b"localhost" || host == name || is_short_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_is_named_with_its_local_suffix_or_without() {
        assert!(names_the_machine(b"studio", b"Studio.local"));
        assert!(names_the_machine(b"studio.local", b"Studio.local"));
        assert!(!names_the_machine(b"studio.local", b"studio"));
        assert!(!names_the_machine(b"studi", b"Studio.local"));
    }
}
