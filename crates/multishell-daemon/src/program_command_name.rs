//! What a recorded run is named: its program, subcommand and flags without
//! their values, so two reads of different branches count as one command.

use std::ffi::OsStr;
use std::path::Path;

const GIT: &str = "git";
const SERVICE_TOOLS: [&str; 2] = ["gh", "circleci"];
/// `gh pr list`: the words before the first flag that say what was asked.
const SERVICE_TOOL_WORDS: usize = 2;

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

/// `None` for a program that is not recorded.
pub(crate) fn recorded_command_name(
    program: &Path,
    arguments: &[impl AsRef<OsStr>],
) -> Option<String> {
    let program = program.file_name()?.to_str()?;
    let arguments: Vec<String> = arguments
        .iter()
        .map(|argument| argument.as_ref().to_string_lossy().into_owned())
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if program == GIT {
        Some(git_command_name(&arguments))
    } else if SERVICE_TOOLS.contains(&program) {
        let words = arguments.into_iter().take_while(|word| !is_option(word));
        let named: Vec<&str> = std::iter::once(program)
            .chain(words.take(SERVICE_TOOL_WORDS))
            .collect();
        Some(named.join(" "))
    } else {
        None
    }
}

fn is_option(word: &str) -> bool {
    word.starts_with('-')
}

/// git's `grep` pattern may start with `-`, and is the user's text besides.
fn takes_a_value(subcommand: &str, option: &str) -> bool {
    subcommand == "grep" && option == "-e"
}

fn git_command_name(arguments: &[&str]) -> String {
    let mut rest = arguments.iter().copied().peekable();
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

    fn named(line: &str) -> Option<String> {
        let mut words = line.split(' ');
        let program = words.next().unwrap();
        let arguments: Vec<&str> = words.collect();
        recorded_command_name(Path::new(program), &arguments)
    }

    #[test]
    fn git_is_named_by_its_subcommand_and_flags_without_their_values() {
        for (line, name) in [
            ("/usr/bin/git", "git"),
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
            assert_eq!(named(line).as_deref(), Some(name), "{line}");
        }
    }

    #[test]
    fn a_service_tool_is_named_by_up_to_two_words_before_its_first_flag() {
        for (line, name) in [
            ("/opt/bin/gh pr list --head mine", "gh pr list"),
            ("gh api repos/a/b/pulls", "gh api repos/a/b/pulls"),
            ("gh --version", "gh"),
            ("circleci run list now", "circleci run list"),
        ] {
            assert_eq!(named(line).as_deref(), Some(name), "{line}");
        }
    }

    #[test]
    fn any_other_program_is_not_recorded() {
        assert_eq!(named("/usr/bin/ssh git status"), None);
        assert_eq!(named("/bin/zsh -c git"), None);
    }
}
