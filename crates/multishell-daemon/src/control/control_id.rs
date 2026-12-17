//! What the command line names a project or worktree by: short, the same every
//! run, and no path, though the app keys both by theirs (agents/command-line.md).

use multishell_core::shared::text::stable_hash;

const PROJECT_PREFIX: &str = "p-";
const WORKTREE_PREFIX: &str = "w-";
const HASH_DIGITS: usize = 8;

/// The id of the project at `path`, as the app spells the path.
pub fn project(path: &str) -> String {
    format!("{PROJECT_PREFIX}{:08x}", stable_hash(path))
}

/// The id of the worktree at `path`, as the app spells the path.
pub fn worktree(path: &str) -> String {
    format!("{WORKTREE_PREFIX}{:08x}", stable_hash(path))
}

/// Spelled as a worktree's id, checked before the app is asked.
pub fn is_worktree(text: &str) -> bool {
    has_hash_after(text, WORKTREE_PREFIX)
}

/// Spelled as a project's id.
pub fn is_project(text: &str) -> bool {
    has_hash_after(text, PROJECT_PREFIX)
}

fn has_hash_after(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|digits| {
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
        assert!(!is_project(&id));
        assert!(is_project(&project("/Users/me/widgets")));
        assert_eq!(worktree(""), "w-811c9dc5");
    }

    #[test]
    fn a_project_and_its_main_worktree_share_digits_under_their_own_letters() {
        let project = project("/Users/me/widgets");
        assert_eq!(
            project.strip_prefix("p-"),
            worktree("/Users/me/widgets").strip_prefix("w-")
        );
        assert_eq!(super::project(""), "p-811c9dc5");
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
