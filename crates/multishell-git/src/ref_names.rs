//! A branch's full ref name, and its short one.

pub(crate) const LOCAL_PREFIX: &str = "refs/heads/";
pub const REMOTE_PREFIX: &str = "refs/remotes/";

/// `refs/heads/feat` for `feat`.
pub fn local_branch_ref(branch: &str) -> String {
    format!("{LOCAL_PREFIX}{branch}")
}

/// `refs/remotes/origin/feat` for `origin` and `feat`.
pub(crate) fn remote_branch_ref(remote: &str, branch: &str) -> String {
    format!("{REMOTE_PREFIX}{remote}/{branch}")
}

/// `feat` of `refs/heads/feat`; any other ref whole.
pub fn short_local_branch(reference: &str) -> &str {
    reference.strip_prefix(LOCAL_PREFIX).unwrap_or(reference)
}
