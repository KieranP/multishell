//! What a recorded run of git is named: its subcommand and flags without their
//! values, so two reads of different branches count as one command.

use std::ffi::OsStr;

const GIT: &str = "git";

/// Their value is the next argument rather than after a `=`.
const GLOBAL_OPTIONS_TAKING_A_VALUE: [&str; 6] = [
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--exec-path",
];
/// Their next word is the action they take, as `worktree remove`.
const SUBCOMMANDS_WITH_ACTIONS: [&str; 7] = [
    "worktree",
    "remote",
    "stash",
    "submodule",
    "notes",
    "sparse-checkout",
    "bisect",
];

fn is_option(word: &str) -> bool {
    word.starts_with('-')
}

/// git's `grep` pattern may start with `-`, and is the user's text besides.
fn takes_a_value(subcommand: &str, option: &str) -> bool {
    subcommand == "grep" && option == "-e"
}

pub(crate) fn git_command_name(arguments: &[impl AsRef<OsStr>]) -> String {
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| argument.as_ref().to_string_lossy())
        .collect();
    let mut rest = arguments.iter().map(AsRef::as_ref).peekable();
    while let Some(option) = rest.next_if(|word| is_option(word)) {
        if GLOBAL_OPTIONS_TAKING_A_VALUE.contains(&option) {
            rest.next();
        }
    }
    let mut words = vec![GIT];
    let Some(subcommand) = rest.next() else {
        return GIT.to_owned();
    };
    words.push(subcommand);
    if SUBCOMMANDS_WITH_ACTIONS.contains(&subcommand) {
        words.extend(rest.next_if(|word| !is_option(word)));
    }
    let mut flags: Vec<&str> = Vec::new();
    while let Some(word) = rest.next_if(|word| *word != "--") {
        if !is_option(word) {
            continue;
        }
        let flag = word.split('=').next().unwrap_or(word);
        if !flags.contains(&flag) {
            flags.push(flag);
        }
        if takes_a_value(subcommand, word) {
            rest.next();
        }
    }
    words.extend(flags);
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_is_named_by_its_subcommand_and_flags_without_their_values() {
        for (line, name) in [
            ("git", "git"),
            (
                "git -C /repo -c a=b status --porcelain=v2 main",
                "git status --porcelain",
            ),
            (
                "git log --format=%H --format=%an main..x -- --not-a-flag",
                "git log --format",
            ),
            (
                "git worktree remove --force /repo/a",
                "git worktree remove --force",
            ),
            ("git worktree --help", "git worktree --help"),
            ("git grep -n -e --secret -- src", "git grep -n -e"),
        ] {
            let arguments: Vec<&str> = line.split(' ').skip(1).collect();
            assert_eq!(git_command_name(&arguments), name, "{line}");
        }
    }
}
