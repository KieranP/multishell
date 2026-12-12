//! Whether git would take a name as a branch: `git-check-ref-format(1)`'s
//! rules, less the full-refname ones; see worktrees/creating-and-removing.md.

const FORBIDDEN: [char; 8] = [' ', '~', '^', ':', '?', '*', '[', '\\'];

/// By byte, as git judges it, after trimming the blanks a field may hold.
/// `@` alone passes: git takes it as `refs/heads/@`.
pub fn is_valid_branch_name(name: &str) -> bool {
    let name = name.trim_matches(|it: char| it == ' ' || it == '\t');
    if name.is_empty() || name == "HEAD" || name.starts_with('-') || name.ends_with('.') {
        return false;
    }
    if name.starts_with('/') || name.ends_with('/') || name.ends_with(".lock") {
        return false;
    }
    if ["..", "@{", "//"].iter().any(|it| name.contains(it)) {
        return false;
    }
    let components_pass = name.split('/').all(|component| {
        !component.is_empty() && !component.starts_with('.') && !component.ends_with(".lock")
    });
    components_pass
        && !name
            .chars()
            .any(|it| FORBIDDEN.contains(&it) || u32::from(it) < 0x20 || it == '\u{7f}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, repository};

    const NAMES: [&str; 39] = [
        "feature",
        "feat/tabs",
        "release-1.2",
        "user/feat.x",
        "a_b-c",
        "ünïcode",
        "my branch",
        "foo..bar",
        "feat.lock",
        "has~tilde",
        "has^caret",
        "has:colon",
        "has?question",
        "has*star",
        "has[bracket",
        "back\\slash",
        "-leading",
        "trailing.",
        "@",
        "ref@{0}",
        ".hidden",
        "a//b",
        "nested/.hidden",
        "",
        "   ",
        "HEAD",
        "head",
        "Head",
        "x@",
        "@x",
        "refs/heads/x",
        "a.locket",
        "x/y.lock",
        "feat~\u{0301}1",
        "a..\u{0301}b",
        "a/.\u{0301}x",
        "feat:\u{0301}x",
        "\u{0301}feat",
        "tab\tinside",
    ];

    /// `check-ref-format --branch` reads `HEAD` and `@` as the current
    /// branch, so the oracle is `git branch` itself.
    fn git_accepts(name: &str, repository: &std::path::Path) -> bool {
        let trimmed = name.trim_matches(|it: char| it == ' ' || it == '\t');
        if trimmed.is_empty() {
            return false;
        }
        let made = std::process::Command::new(git_for_tests())
            .args(["branch", "--", trimmed])
            .current_dir(repository)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        if !made.status.success() {
            return false;
        }
        std::process::Command::new(git_for_tests())
            .args(["branch", "-D", "--", trimmed])
            .current_dir(repository)
            .output()
            .unwrap();
        true
    }

    #[test]
    fn every_name_agrees_with_what_git_will_create() {
        let (_scratch, top) = repository();
        for name in NAMES {
            assert_eq!(
                is_valid_branch_name(name),
                git_accepts(name, &top),
                "{name:?}"
            );
        }
    }
}
