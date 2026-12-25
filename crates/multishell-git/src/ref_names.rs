//! A branch's full ref name, and its short one.

pub const LOCAL_PREFIX: &str = "refs/heads/";
pub const REMOTE_PREFIX: &str = "refs/remotes/";

/// `feat` of `refs/heads/feat`; any other ref whole.
pub fn short_local_branch(reference: &str) -> &str {
    reference.strip_prefix(LOCAL_PREFIX).unwrap_or(reference)
}
