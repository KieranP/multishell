//! What the command line names a project or worktree by: short, the same every
//! run, and no path, though the app keys both by theirs (agents/command-line.md).

use crate::state_paths::stable_hash;

const WORKTREE_PREFIX: &str = "w-";
const HASH_DIGITS: usize = 8;

/// The id of the worktree at `path`, as the app spells the path.
pub fn worktree(path: &str) -> String {
    format!("{WORKTREE_PREFIX}{:08x}", stable_hash(path))
}

/// Spelled as a worktree's id, checked before the app is asked.
pub fn is_worktree(text: &str) -> bool {
    text.strip_prefix(WORKTREE_PREFIX).is_some_and(|digits| {
        digits.len() == HASH_DIGITS
            && digits
                .bytes()
                .all(|it| matches!(it, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktrees_id_is_the_same_every_run_and_spelled_as_one() {
        let id = worktree("/Users/me/widgets");
        assert_eq!(id, worktree("/Users/me/widgets"));
        assert_ne!(id, worktree("/Users/me/gadgets"));
        assert!(is_worktree(&id), "{id}");
        assert_eq!(worktree(""), "w-811c9dc5");
    }

    #[test]
    fn only_w_and_eight_lower_case_hex_digits_spell_a_worktrees_id() {
        for text in ["w-0123abcd", "w-ffffffff"] {
            assert!(is_worktree(text), "{text}");
        }
        for text in [
            "p-0123abcd",
            "w-0123ABCD",
            "w-0123abc",
            "w-0123abcde",
            "0123abcd",
            "w-0123abcg",
        ] {
            assert!(!is_worktree(text), "{text}");
        }
    }
}
