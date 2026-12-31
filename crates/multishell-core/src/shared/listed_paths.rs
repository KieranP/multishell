//! A worktree file list: one path per line inside the repository, mirrored
//! into each new worktree. See docs/design/hooks.md and settings/values-and-trust.md.

use std::collections::HashSet;
use std::path::{Component, Path};

use super::text::listed_entries;
use crate::trimming::trimmed_spaces;

/// A list's entries without repeats.
pub fn listed_paths(list: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    listed_entries(list)
        .filter(|entry| seen.insert(*entry))
        .map(str::to_owned)
        .collect()
}

/// Spelled to stay strictly under the repository, without asking the disk:
/// a `..` past the depth reached leaves it. `~` and variables are never expanded.
pub fn listed_path_stays_inside(entry: &str) -> bool {
    let entry = trimmed_spaces(entry);
    if entry.starts_with(['/', '~', '$']) {
        return false;
    }
    let mut depth: usize = 0;
    for component in Path::new(entry).components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => match depth.checked_sub(1) {
                Some(shallower) => depth = shallower,
                None => return false,
            },
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    depth > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_drops_blanks_comments_and_repeats() {
        assert_eq!(
            listed_paths("  .env \n\n# local only\nnode_modules\n.env\n"),
            [".env", "node_modules"]
        );
    }

    #[test]
    fn a_lists_lines_end_at_any_break_and_lose_a_zero_width_space_at_an_edge() {
        assert_eq!(
            listed_paths(".env\u{200b}\rnode_modules\u{2028}\u{200b}vendor\r\n\u{200b}# local"),
            [".env", "node_modules", "vendor"]
        );
    }

    #[test]
    fn a_listed_path_under_the_repository_stays_inside() {
        for entry in [
            ".env",
            "config/local.yml",
            "a/../b",
            "./vendor",
            "*.env",
            "a/b/../c",
            "  .env  ",
            "deep/nested/path/file.txt",
            "cost$.txt",
            "src/a$b/c",
            "odd~name",
        ] {
            assert!(listed_path_stays_inside(entry), "{entry:?}");
        }
    }

    #[test]
    fn a_listed_path_reaching_outside_the_repository_is_refused() {
        for entry in [
            "~/.ssh/id_ed25519",
            "\u{200b}~/.ssh/id_ed25519",
            "~",
            "~root/.ssh",
            "/Users/dev/.ssh/id_ed25519",
            "/etc/passwd",
            "/",
            "$HOME/.aws.json",
            "${HOME}/.aws.json",
            "../secrets",
            "a/../../b",
            "..",
            "../",
            "a/b/../../../c",
            "./../x",
            ".",
            "./",
            "",
            "   ",
            "a/../..",
        ] {
            assert!(!listed_path_stays_inside(entry), "{entry:?}");
        }
    }

    #[test]
    fn a_path_that_leaves_and_comes_back_by_the_repositorys_name_is_refused() {
        assert!(!listed_path_stays_inside("../multishell/.env"));
    }
}
